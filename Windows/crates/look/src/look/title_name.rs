//! The name of a film or series over its artwork.

use std::cell::RefCell;
use std::rc::Rc;

use pplay_base::exec::millis;
use pplay_base::net::Url;
use pplay_pictures::{Cut, Haste, Pictures, ShownPicture};
use pplay_ui::{Act, Align, Cx, El, Picture, Role, Says, Transition, View, els, image, size, with_animation, zstack};

use crate::env::LookCx;
use crate::look::big_title;
use crate::motion::Motion;

/// The name of a film or series over its artwork: in its own lettering, or in the theme's while that isn't there. Both stand on the same line,
/// so what is below them stays where it is.
#[derive(Clone)]
pub struct TitleName {
    pub name: Rc<str>,
    pub logo: Option<Url>,
    /// The size of the theme's lettering. Its own is as high as two lines of that.
    pub size: f64,
    /// The room it has.
    pub width: f64,
    pub is_centred: bool,
    /// Once it can be seen, in whichever lettering.
    pub on_there: Option<Act>,
}

#[derive(Clone, PartialEq)]
struct Attempt { address: Option<Url>, cut: Cut, is_offline: bool, /// The store let go of it before this one could keep it.
    is_missing: bool }

impl TitleName {
    pub fn new(name: impl Into<Rc<str>>, logo: Option<Url>, size: f64, width: f64) -> TitleName { TitleName { name: name.into(), logo, size, width, is_centred: false, on_there: None } }
    pub fn centred(self, is_centred: bool) -> TitleName { TitleName { is_centred, ..self } }
}

impl View for TitleName {
    fn body(&self, cx: &mut Cx) -> El {
        let (scale, letters, is_offline) = (cx.display_scale(), cx.letters(), cx.is_offline());
        let (made, shown) = (cx.state(|| None::<(Url, Cut, Picture)>), cx.keep(|| RefCell::new(ShownPicture::default())));
        // A picture that is on the device comes within this moment, so the name doesn't flash up before it.
        let is_late = cx.state(|| false);

        let cut = Cut::logo(size(self.width.min((430.0 * letters).round()), (self.size * letters * 2.1).round()), scale);
        let logo = self.logo.clone();
        let exact = made.with(|made| made.as_ref().filter(|made| Some(&made.0) == logo.as_ref() && made.1 == cut).map(|made| made.2.clone()))
            .or_else(|| Pictures::shared().ready(logo.as_ref(), &cut)).or_else(|| shown.borrow().picture(logo.as_ref(), &cut));
        // While a window changes its size, the last one stays until the right one is there.
        let picture = exact.clone().or_else(|| made.with(|made| made.as_ref().filter(|made| logo.as_ref() == Some(&made.0)).map(|made| made.2.clone())));
        let shows_words = is_late.get() || logo.is_none();
        let is_there = picture.is_some() || shows_words;

        let inside = match picture {
            Some(picture) => image(picture, scale).transition(Transition::Opacity),
            None => big_title(self.name.clone(), self.size, self.width, self.is_centred).opacity(if shows_words { 1.0 } else { 0.0 }).transition(Transition::Opacity),
        };
        let (on_there, has_logo, forget) = (self.on_there.clone(), logo.is_some(), shown.clone());
        let attempt = Attempt { address: logo.clone(), cut, is_offline, is_missing: exact.is_none() };
        zstack(els![inside]).align(if self.is_centred { Align::BOTTOM } else { Align::BOTTOM_LEADING })
            .on_change_initial(is_there, move |_, is_there| if *is_there && let Some(tell) = &on_there { tell() })
            .task(move || async move { if has_logo { millis(200).await } is_late.set(true) })
            .task_id(attempt, move || {
                let (logo, exact, shown) = (logo.clone(), exact.clone(), shown.clone());
                async move {
                    let Some(logo) = logo else { return };
                    if let Some(exact) = exact { return shown.borrow_mut().keep(exact, &logo, cut) }
                    // There are only one or two on a page, and words that turn into others are seen at once.
                    let Some(picture) = Pictures::shared().picture(&logo, cut, Haste::VeryHigh).await else { return };
                    with_animation(Motion::FADE, || made.set(Some((logo, cut, picture))));
                }
            })
            .on_disappear(move || forget.borrow_mut().forget())
            .says(Says { label: Some(self.name.clone()), role: Some(Role::Heading), is_whole: true, ..Says::default() })
    }
    fn same(&self, other: &Self) -> bool {
        self.name == other.name && self.logo == other.logo && self.size == other.size && self.width == other.width && self.is_centred == other.is_centred && self.on_there.is_none() && other.on_there.is_none()
    }
}
