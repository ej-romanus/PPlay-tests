//! A film or episode the viewer is in the middle of.

use crate::prelude::*;
use crate::title::{Begun, HasTitleMenu, MenuWishes};
use pplay_logic::home::HomeKept;

/// A film or episode the viewer is in the middle of. The arrow goes on with it, and everything around the arrow opens its page.
#[derive(Clone)]
pub struct KeptCard {
    pub kept: HomeKept,
    /// An add-on has sources.
    pub can_play: bool,
    /// Off without a connection, when it isn't on the device either.
    pub is_here: bool,
}

impl KeptCard {
    fn play(kept: &HomeKept, from_start: bool) { Stage::shared().play(&kept.next(), PlayWishes { about: Some(kept.film()), from_start }, Core::shared()) }

    fn begun(&self) -> Begun {
        let (plays, kept) = (self.can_play && self.is_here, &self.kept);
        let act = |from_start: bool| { let kept = kept.clone(); Rc::new(move || KeptCard::play(&kept, from_start)) as Act };
        let unlist = kept.clone();
        Begun {
            play: plays.then(|| (kept.play_label(), kept.spoken_play(), act(false))), restart: (plays && kept.has_started()).then(|| act(true)),
            unlist: Rc::new(move || unlist.unlist(Core::shared())),
        }
    }

    /// The arrow is in the middle, and the name below.
    fn art(&self, size: Size) -> El {
        let kept = &self.kept;
        match kept.still() {
            Some(wanted) => EpisodePicture { wanted, title: kept.next(), size, shape: ArtShape::Still, number: None, writes_name: false }.el(),
            None => TitlePicture::new(kept.next(), size).wide().shape(ArtShape::Still).without_name().decided(!kept.is_deciding()).el(),
        }
    }

    fn card(&self, cx: &mut Cx, poster: &Poster) -> El {
        let (theme, size, kept) = (cx.theme(), cx.measures().still(), &self.kept);
        let lines = if cx.text_size().is_accessibility() { 2 } else { 1 };
        let words = vstack(2.0, els![
            text(kept.title.name.as_str()).lettering(15.0, SemiBold).fg(theme.text),
            kept.detail().map(|detail| text(detail).lettering(13.0, Regular).fg(theme.muted)),
        ]).align(H::Leading).line_limit(lines).text_align(H::Leading).pad_trailing(10.0);  // The next card's words begin right after the picture.
        let label = vstack(7.0, els![
            self.art(size).opacity(if self.is_here { 1.0 } else { 0.5 }).tells_place(),
            kept_line(kept.line_id("home"), kept.line(), size.w),
            words,
        ]).align(H::Leading).width_at(size.w, H::Leading);
        let me = self.clone();
        title_card(kept.next(), move || me.art(size), label).still().el()
            .says(Says { label: Some(kept.spoken_card(self.is_here).into()), is_whole: true, ..Says::default() }).speaks_menu(poster, self.begun())
    }
}

impl View for KeptCard {
    fn body(&self, cx: &mut Cx) -> El {
        let (size, poster, kept) = (cx.measures().still(), Poster::from(&self.kept.title), self.kept.clone());
        zstack(els![
            self.card(cx, &poster),
            // The screen reader has it among the card's actions.
            (self.can_play && self.is_here).then(|| PlayBadge.el().press_button(move || KeptCard::play(&kept, false)).frame(size.w, size.h).accessibility_hidden(true)),
        ]).align(Align::TOP).title_menu_with(&poster, MenuWishes { begun: Some(self.begun()), ..MenuWishes::default() })
    }
}

/// How far someone is, under the picture. One that wasn't started keeps the room, so that all names stand on one line.
#[track_caller]
fn kept_line(id: String, done: Option<f64>, width: f64) -> El {
    part(move |cx| {
        let theme = cx.theme();
        zstack(match done {
            Some(done) => els![Shape::rounded(1.5).fill(theme.faint(0.22)), moving_line(id.as_str(), done, move |done| filled_part(done, width, theme.progress()))],
            None => els![],
        }).align(Align::LEADING).frame(width, 3.0).accessibility_hidden(true)
    })
}

/// In the middle of a picture of fixed size, so it doesn't grow with the text. Nothing stands around it. A soft shade behind it and a thin dark rim keep it in
/// sight on bright pictures. The shade is a finished picture, so nothing is blurred while a row moves.
pub struct PlayBadge;

impl View for PlayBadge {
    fn body(&self, _: &mut Cx) -> El {
        // More room for a finger than one sees.
        zstack(els![named_icon("icon-play-shade", 76.0, 76.0), named_icon("icon-play", 43.0, 43.0).fg(Tone::BLACK.opacity(0.4)), named_icon("icon-play", 38.0, 38.0).fg(Tone::WHITE)]).frame(76.0, 76.0)
    }
}
