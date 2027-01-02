//! What a hand or a key is doing with the film, over the picture.

use pplay_base::dates;
use pplay_logic::player::controls::PlayerLayout;
use pplay_logic::player::preview::{Previews, Scrub};
use pplay_logic::player::touch::{Fingers, Shown, Swipe, TouchNotes as Notes};
use pplay_logic::player::{Chapter, Clock, PlayerModel};

use crate::player::{FilmTag, OnFilm, SkipArrow, preview_picture};
use crate::prelude::*;

pub struct TouchNotes {
    pub fingers: Rc<Fingers>,
    pub model: Rc<PlayerModel>,
    pub previews: Rc<Previews>,
    pub layout: PlayerLayout,
    pub shows_controls: bool,
    /// The large buttons, which show a skip themselves.
    pub shows_middle: bool,
}

impl View for TouchNotes {
    fn body(&self, _: &mut Cx) -> El {
        let (layout, shown, shows_controls) = (self.layout, self.fingers.shown.get(), self.shows_controls);
        let at_middle = |el: El| el.position(layout.size.w / 2.0, layout.middle());
        let tag = |words: String, show: Option<Icon>| FilmTag { words, layout, icon: show, shows_controls }.el();
        let note = match &shown {
            Some(Shown::Skipped(seconds)) => (!self.shows_middle).then(|| self.skip_note(seconds.signum()).id(("skip", seconds.signum()))),
            Some(Shown::Moving { from, to }) => Some(at_middle(self.move_note(*from, *to)).id("moving")),
            Some(Shown::Brightness(level)) => Some(self.meter(tr!("Brightness"), Icon::Sun, *level, true).id("brightness")),
            Some(Shown::Volume(level)) => Some(self.meter(tr!("Volume"), if *level > 0.0 { Icon::Sound } else { Icon::Soundoff }, *level, false).id("volume")),
            Some(Shown::Fast { stays }) => Some(tag(Notes::fast(*stays), Some(Icon::Speed)).id("fast")),
            // The large button shows it already. It is there and gone at once, like the pause itself.
            Some(Shown::Paused(paused)) => (!shows_controls).then(|| {
                at_middle(icon(if *paused { Icon::Pause } else { Icon::Play }, 50.0).still().on_film().accessibility_hidden(true)).transition(Transition::Identity).id("paused")
            }),
            Some(Shown::Word(word)) => Some(tag(word.clone(), None).id("word")),
            None => None,
        };
        let sweep = match shown { Some(Shown::Moving { from, to }) if from != to => Some(to), _ => None };
        let (sets, clears, model) = (self.previews.clone(), self.previews.clone(), self.model.clone());
        zstack(els![note]).animation(Motion::FADE, self.fingers.shown.with(Option::is_none)).allows_hit_testing(false)
            .on_change(sweep, move |_, to| sets.set_sweep(to.map(|to| Scrub::sweep(to, model.duration.peek()))))
            .on_disappear(move || clears.set_sweep(None))
    }
}

impl TouchNotes {
    /// The controls' own button, where they have it, while they are away.
    fn skip_note(&self, way: i64) -> El {
        SkipArrow { way, fingers: self.fingers.clone(), layout: self.layout, size: None }.el().on_film().env(&TEXT_SIZE, TextSize::LARGE)
            .position(self.layout.skip_place(way), self.layout.middle()).accessibility_hidden(true)
    }

    /// Where letting go takes the film, with its picture above the words, so that those never move.
    fn move_note(&self, from: f64, to: f64) -> El {
        let (layout, previews, shape) = (self.layout, self.previews.clone(), self.model.shape.get());
        let chapter = self.model.chapters.with(|all| Chapter::at(all, to).map(|chapter| chapter.title.clone())).unwrap_or_default();
        part(move |cx| {
            let picture = if from == to || previews.is_off() { None } else { previews.current() };
            let has_none = picture.is_none();
            let over = picture.zip(Notes::picture_width(&layout, shape))
                .map(|(picture, width)| preview_picture(Some(picture), width, 2.0, shape).fixed_size().guide(V::Top, |size| size.h + 10.0).transition(Transition::Opacity));
            vstack(2.0, els![
                text(Clock::text(to)).lettering(34.0, Bold),
                text(Notes::way(from, to)).lettering(16.0, SemiBold),
                (!chapter.is_empty()).then(|| text(chapter.clone()).lettering(15.0, Medium).line_limit(1)),
            ]).monospaced_digit().on_film().overlay_at(Align::TOP, zstack(els![over]).align(Align::TOP))
                // Only the first one comes softly.
                .animation(Motion::quick(cx.reduces_motion()), has_none).max_width(340.0).text_up_to(TextSize::XXX_LARGE).accessibility_hidden(true)
        })
    }

    fn meter(&self, name: String, show: Icon, level: f64, is_on_left: bool) -> El {
        let (layout, fingers) = (self.layout, self.fingers.clone());
        part(move |cx| {
            let (theme, is_still, height) = (cx.theme(), cx.reduces_motion(), Notes::meter_height(&layout));
            // Away from the end that the hand pushes against.
            let gives = if is_still { 1.0 } else { 1.0 + Swipe::gives(fingers.past.get()) / height.max(1.0) };
            let side = if is_on_left { H::Leading } else { H::Trailing };
            let (from, to) = if is_on_left { (Unit::LEADING, Unit::TRAILING) } else { (Unit::TRAILING, Unit::LEADING) };
            vstack(11.0, els![
                changing_icon(show, 27.0),
                zstack(els![color(Tone::WHITE.opacity(0.34)), color(theme.hero_play).height(height * level)]).align(Align::BOTTOM).frame(10.0, height)
                    .clip_shape(Shape::rounded(theme.corner.min(5.0))).scale_xy(1.0, gives, if level > 0.5 { Unit::BOTTOM } else { Unit::TOP }),
                text(dates::percent(level)).lettering(15.0, Bold).monospaced_digit(),
            ]).text_up_to(TextSize::XXX_LARGE).fg(Tone::WHITE).width(60.0).pad_x(layout.side()).fill_height(Align::CENTER)
                .background(fill(linear(&[Tone::BLACK.opacity(0.7).into(), Color::CLEAR], from, to)).width(60.0 + layout.side() * 2.0 + 100.0).offset(if is_on_left { 50.0 } else { -50.0 }, 0.0))
                .fill_width(side)
        }).says(Says { label: Some(name.into()), value: Some(dates::percent(level).into()), is_whole: true, ..Says::default() })
    }
}

/// Watches the film's time while there is a part that repeats, and only then.
pub struct LoopKeeper { pub fingers: Rc<Fingers>, pub model: Rc<PlayerModel> }

impl View for LoopKeeper {
    fn body(&self, _: &mut Cx) -> El {
        if self.fingers.repeats.with(Option::is_none) { return empty() }
        let fingers = self.fingers.clone();
        empty().on_change(self.model.time.get(), move |_, time| fingers.plays(*time))
    }
}
