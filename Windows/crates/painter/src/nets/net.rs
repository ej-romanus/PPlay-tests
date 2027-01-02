//! One network, whichever way it is done.

use pplay_d3d::Graphics;
use windows::Win32::Foundation::{E_FAIL, E_INVALIDARG, E_POINTER};
use windows::Win32::Graphics::Direct3D11::{ID3D11DeviceContext, ID3D11ShaderResourceView, ID3D11UnorderedAccessView};
use windows::core::{Error, Result};

use super::card::{Card, Times};
use super::choose::{Way, best};
use super::model::Model;
use super::pace::plain;
use super::plan::SAFE;
use super::tensor::Tensor;

/// One of them, ready for films of one size.
pub struct Net { way: Done, times: Option<Times>, has_colour: bool, scale: u32, form: String }
// SAFETY: it is made on one thread and then used by another alone. Direct3D's objects don't belong to a thread, and the context that all share is only used
// while [`Graphics::lock`] is held.
unsafe impl Send for Net {}
enum Done { Card(Card), Tensor(Box<Tensor>) }

/// What goes into it. Both are ordinary 2D textures with one level, and are read from their first dot on.
pub struct Input<'a> {
    /// As large as the film: light from 0 (black) to 1 (white) in red. For one that sees the whole picture, its red, green and blue instead
    /// (`ArtCNN_C4F32_Chroma`: light, blue and red).
    pub light: &'a ID3D11ShaderResourceView,
    /// Half as large both ways, rounded up: blue and red around 0.5, so that grey is 0.5 in both. Only PPlay's two large ones look at it.
    pub colour: &'a ID3D11ShaderResourceView,
}

/// What comes out of it, in the same numbers. Both are `R16_FLOAT` and `R16G16_FLOAT`.
pub struct Output<'a> {
    /// [`Net::scale`] times as large as the film. Four values for each dot (`R16G16B16A16_FLOAT`) for one that gives the whole picture.
    pub light: &'a ID3D11UnorderedAccessView,
    /// As large as the film, one dot of colour for each of its dots. Only used when [`Net::has_colour`].
    pub colour: &'a ID3D11UnorderedAccessView,
}

/// What was asked for, which is there whenever the call said so.
pub(super) fn made<T>(what: Option<T>) -> Result<T> { what.ok_or_else(|| Error::from(E_POINTER)) }
pub(super) fn broken() -> Error { Error::from(E_FAIL) }

impl Net {
    /// Whether there is one by that name, such as `ArtCNN_C4F16_Anime.glsl`. The names are those of the shader files that they came from.
    pub fn knows(which: &str) -> bool { Model::knows(plain(which)) }

    /// Milliseconds that it will take for a picture on this card, 0 where nobody can say. Slow the first time, when it is measured.
    pub fn expected(graphics: &Graphics, which: &str, size: (u32, u32)) -> f64 {
        Model::read(plain(which)).map_or(0.0, |model| best(graphics.adapter(), &model).1 * size.0 as f64 * size.1 as f64 / 1e6)
    }

    /// Makes all that it needs for films of that size, in the form that is the quickest on this card. Slow, so on a thread of its own.
    pub fn open(graphics: &Graphics, which: &str, size: (u32, u32)) -> Result<Net> {
        let model = Model::read(plain(which)).ok_or_else(|| Error::from(E_INVALIDARG))?;
        if size.0 == 0 || size.1 == 0 { return Err(E_INVALIDARG.into()) }
        let (way, _) = best(graphics.adapter(), &model);
        let (done, form) = match way {
            Way::Shaders(form) => (Card::open(graphics.device(), &model, form, size, true).map(Done::Card), form),
            Way::DirectML => (Tensor::open(graphics.device(), graphics.context(), graphics.adapter(), &model, size)
                .map(|tensor| Done::Tensor(Box::new(tensor))), SAFE),
        };
        // Whatever goes wrong with the quickest way, there is one that always works.
        let (done, way) = match done {
            Ok(done) => (done, way),
            Err(error) if graphics.is_lost() || form == SAFE && way != Way::DirectML => return Err(error),
            Err(_) => (Done::Card(Card::open(graphics.device(), &model, SAFE, size, true)?), Way::Shaders(SAFE)),
        };
        Ok(Net { way: done, times: Times::new(graphics.device()).ok(), has_colour: model.has_colour(), scale: model.scale(), form: way.name() })
    }

    /// It makes the film's colour as well.
    pub fn has_colour(&self) -> bool { self.has_colour }
    pub fn scale(&self) -> u32 { self.scale }
    /// How it is done here, such as "late 2x2 half" or "directml", for the log.
    pub fn form(&self) -> &str { &self.form }

    /// Gives one picture to the graphics card and waits for nothing. Every state that it needs it sets by itself, and afterwards none of these textures
    /// is bound any more.
    pub fn run(&mut self, context: &ID3D11DeviceContext, input: &Input, output: &Output) -> Result<()> { self.draw(context, input, output, false) }

    /// The same for a drawn film, of whose pictures often only a mouth or an arm is new: `output` must still have what this made the last time, and only what
    /// changed since is made again. The card finds out by itself what that is. The first time, and after [`Net::forget`], it is all of it.
    pub fn run_changes(&mut self, context: &ID3D11DeviceContext, input: &Input, output: &Output) -> Result<()> { self.draw(context, input, output, true) }
    /// Whether [`Net::run_changes`] saves anything here.
    pub fn finds_changes(&self) -> bool { matches!(&self.way, Done::Card(card) if card.finds_changes()) }
    /// The textures have something else in them now.
    pub fn forget(&mut self) { if let Done::Card(card) = &mut self.way { card.forget() } }

    fn draw(&mut self, context: &ID3D11DeviceContext, input: &Input, output: &Output, only_changes: bool) -> Result<()> {
        match &mut self.way {
            Done::Card(card) => {
                if let Some(times) = &mut self.times { times.begin(context) }
                card.run(context, input, output, only_changes);
                if let Some(times) = &mut self.times { times.end(context) }
                Ok(())
            }
            Done::Tensor(tensor) => tensor.run(context, input, output),
        }
    }

    /// What a picture took of the card lately, 0 while nobody knows. With [`Net::run_changes`] some take next to nothing, so a mean belongs to the caller.
    pub fn milliseconds(&self) -> f64 {
        match &self.way { Done::Card(_) => self.times.as_ref().map_or(0.0, Times::milliseconds), Done::Tensor(tensor) => tensor.milliseconds() }
    }
}
