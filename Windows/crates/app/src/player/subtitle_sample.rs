//! A line in the viewer's own style, for choosing it. The film's real ones come from the renderer, so this only comes close.

use pplay_draw::text::{Face, Font};
use pplay_logic::player::look::{SampleEdge, SubtitleLook, SubtitleSample as Sample, SubtitleStyle, colour};

use crate::prelude::*;

/// - `picture`: how high the picture is that it stands on, or would.
/// - `has_box`: single words share one box, which is drawn behind all of them.
#[track_caller]
pub fn subtitle_sample_in(words: impl Into<Rc<str>>, look: &SubtitleLook, picture: f64, scale: f64, has_box: bool) -> El {
    let (size, letters) = (Sample::letters(picture, scale), look.letters());
    let face = Face::Family { name: look.family().into(), weight: if letters.is_bold { 700 } else { 400 } };
    let words = text(words.into()).font(Font { face, size, tracking: Sample::spacing(look, picture, scale), even_digits: false, italic: letters.is_slanted }).text_align(H::Center);
    let inside = words.clone().fg(Sample::tone(look));
    let shaded = |el: El, shadow: pplay_logic::player::look::SampleShadow| el.shadow(shadow.tone.into(), shadow.blur, shadow.x, shadow.y);
    match Sample::edge(look, size, has_box) {
        SampleEdge::Shadows(shadows) => shadows.into_iter().fold(inside, shaded),
        SampleEdge::Ring(ring) => {
            let copies: Vec<El> = ring.places().enumerate().map(|(at, (x, y))| words.clone().fg(Tone { opacity: 1.0, ..ring.tone }).offset(x, y).id(at)).collect();
            let edge = (!copies.is_empty()).then(|| {
                let all = zstack(copies).grouped();
                (if ring.blur > 0.0 { all.blur(ring.blur) } else { all }).opacity(ring.tone.opacity).accessibility_hidden(true)
            });
            let all = match edge { Some(edge) => inside.background(edge), None => inside };
            match ring.shadow { Some(shadow) => shaded(all.grouped(), shadow), None => all }
        }
        SampleEdge::Box { tone, across, down } => inside.pad_x(across).pad_y(down).background(color(tone)),
        SampleEdge::Nothing => inside,
    }.fixed(false, true)
}

#[track_caller]
pub fn subtitle_sample(words: impl Into<Rc<str>>, look: &SubtitleLook, picture: f64, scale: f64) -> El { subtitle_sample_in(words, look, picture, scale, true) }

/// Behind the samples in lists.
pub fn behind_samples() -> Tone { colour(Sample::BEHIND) }

/// The five styles beside each other, each as it looks. 58 is their usual height.
#[track_caller]
pub fn style_tiles(style: SubtitleStyle, height: f64, set: impl Fn(SubtitleStyle) + 'static) -> El {
    let set = Rc::new(set);
    hstack(6.0, for_each(SubtitleStyle::ALL.iter().copied(), |one| one.raw(), |one| {
        let (is_on, set) = (one == style, set.clone());
        part(move |cx| {
            let (theme, set) = (cx.theme(), set.clone());
            let shape = Shape::rounded(theme.small_corner);
            vstack(4.0, els![
                subtitle_sample("Abc", &SubtitleLook::of(one), 230.0, 1.0).fill_all(Align::CENTER).back(behind_samples(), shape.clone())
                    .when(is_on, |tile| tile.overlay(shape.border(theme.accent, 3.0))),
                text(one.name()).lettering(13.0, if is_on { Bold } else { Medium }).line_limit(1).minimum_scale_factor(0.7).fg(if is_on { theme.text } else { theme.muted }),
            ]).height(height).press_button(move || set(one))
                .says(Says { label: Some(one.name().into()), role: Some(Role::Button), is_selected: is_on.then_some(true), is_whole: true, ..Says::default() })
        })
    }))
}
