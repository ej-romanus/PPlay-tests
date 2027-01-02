//! What the sites think of a title, and the page with the viewer's own key for more of them.

use crate::prelude::*;
use pplay_logic::title::{KeyStep, Rating, RatingSite, RatingsLibrary, RatingsPage as Keys};

/// What the sites think, beside each other: the number as people know it with the site's own mark, and the site's name under it.
#[derive(Clone, PartialEq)]
pub struct TitleRatings { pub ratings: Rc<[Rating]> }

impl View for TitleRatings {
    fn body(&self, cx: &mut Cx) -> El {
        let some = |from: usize, step: usize| self.ratings.iter().enumerate().skip(from).step_by(step).map(|(place, rating)| rating_view(rating).id(place)).collect::<Vec<_>>();
        if cx.text_size().is_accessibility() { return vstack(10.0, some(0, 1)).align(H::Leading) }
        let column = |from: usize| vstack(10.0, some(from, 2)).align(H::Leading);
        fits(Some(Axis::Across), els![
            hstack(20.0, some(0, 1)).align(V::Top),
            // All are equally high, so two columns stand as a grid does.
            hstack(28.0, els![column(0), column(1)]).align(V::Top),
        ])
    }
    fn same(&self, other: &Self) -> bool { self == other }
}

#[track_caller]
fn rating_view(rating: &Rating) -> El {
    let (value, mark, site): (Rc<str>, _, _) = (rating.value.as_str().into(), rating.mark(), rating.site);
    part(move |cx| {
        let (theme, height) = (cx.theme(), cx.scaled(17.0));
        vstack(1.0, els![
            hstack(height * 0.35, els![
                text(value.clone()).lettering(17.0, Bold).fg(theme.text),
                mark.map(|mark| named_icon(mark, 400.0, if site == RatingSite::Letterboxd { height * 0.72 } else { height })),
            ]),
            text(site.name()).lettering(13.0, Regular).fg(theme.muted),
        ]).align(H::Leading).line_limit(1).says(Says { label: Some(format!("{}, {value}", site.name()).into()), is_whole: true, ..Says::default() })
    })
}

/// The page of Settings where the viewer's own key for MDBList goes.
pub struct RatingsPage { pub go_back: Option<Act> }

impl View for RatingsPage {
    fn body(&self, cx: &mut Cx) -> El {
        let keys = cx.keep(Keys::new);
        let keys = (*keys).clone();
        NamedPage { go_back: self.go_back.clone(), limit: Some(640.0), ..NamedPage::new(tr!("Ratings"), els![
            words(Keys::about(), false),
            keys.has_key.get().map(|has_key| if has_key { SavedKey(keys.clone()).el().id("saved") } else { KeyField(keys.clone()).el().id("field") }),
            words(Keys::who_hears_what(), true),
        ]) }.el()
    }
}

#[track_caller]
fn words(words: String, is_small: bool) -> El {
    part(move |cx| {
        let theme = cx.theme();
        text(words.as_str()).lettering(if is_small { 14.0 } else { 16.0 }, Regular).line_spacing(2.0).fg(if is_small { theme.muted } else { theme.text }).fixed(false, true)
    }).in_margins()
}

struct SavedKey(Rc<Keys>);

impl View for SavedKey {
    fn body(&self, cx: &mut Cx) -> El {
        let (theme, asks, keys) = (cx.theme(), cx.state(|| false), self.0.clone());
        vstack(14.0, els![
            card(els![hstack(13.0, els![icon(Icon::Check, 22.0).fg(theme.ink), text(tr!("Your MDBList key is saved")).lettering(16.0, Medium)]).pad_x(14.0).pad_y(10.0).min_height(54.0)
                .says(Says { is_whole: true, ..Says::default() })]),
            ThemeButton::new(ButtonLook::Quiet).height(50.0).fills().button(move || asks.set(true), text(tr!("Remove the key"))).in_margins(),
        ]).align(H::Leading).dialog(asks.bind(), move || {
            let keys = keys.clone();
            Dialog::new(tr!("Remove the key?")).message(tr!("Titles then show only what needs no key."))
                .button(tr!("Remove the key"), ButtonRole::Destructive, move || keys.remove(RatingsLibrary::shared()))
        })
    }
}

struct KeyField(Rc<Keys>);

impl View for KeyField {
    fn body(&self, cx: &mut Cx) -> El {
        let (theme, keys, is_typing, step) = (cx.theme(), &self.0, cx.state(|| false), self.0.step.get());
        let check: Act = { let keys = keys.clone(); Rc::new(move || { is_typing.set(false); keys.check(RatingsLibrary::shared().clone()) }) };
        let (enter, save) = (check.clone(), check);
        let typed = { let (now, next) = (keys.clone(), keys.clone()); Bind::new(move || now.key.get(), move |text| next.typed(text)) };
        vstack(14.0, els![
            text_field(typed, tr!("Paste your MDBList key")).secret().prompt_color(theme.muted.into()).tint(theme.accent.into()).on_submit(move || enter()).el()
                .focused(is_typing.bind()).accessibility_label(tr!("MDBList key")).boxed().disabled(step == KeyStep::Checking),
            Keys::problem(step).map(|problem| text(problem).lettering(15.0, Medium).fixed(false, true)),
            ThemeButton::new(ButtonLook::Main).height(50.0).fills().button(move || save(), text(if step == KeyStep::Checking { tr!("Checking the key") } else { tr!("Save the key") }))
                .disabled(!keys.can_check()),
            ThemeButton::new(ButtonLook::Quiet).height(50.0).fills().button(|| open_link(Keys::SITE), text(tr!("Get a key at mdblist.com"))),
        ]).align(H::Leading).in_margins()
    }
}
