//! What the player says by itself, over the film.

use pplay_logic::home::HomeWords;
use pplay_logic::player::controls::{PlayerLayout, PlayerWords};
use pplay_logic::player::{Companion, PlayerModel};
use pplay_logic::player::touch::Fingers;

use crate::player::{FILM_MUTED, RING, film_ring};
use crate::prelude::*;

/// What lies on a film and has to be read on snow and daylight too.
pub const ON_FILM: Tone = Tone::BLACK.opacity(0.78);

pub trait OnFilm {
    /// For words and icons that stand on the film by themselves: white, without a box, and with a small soft shadow so that they show over snow and daylight.
    fn on_film(self) -> El;
    /// The look of the buttons that stand on the film by themselves: only their words, with room around them.
    fn film_words(self) -> El;
    /// Away from the left and the lower edge, above the dock while that is there.
    fn at_film_foot(self, layout: &PlayerLayout, shows_controls: bool) -> El;
}

impl OnFilm for El {
    #[track_caller]
    fn on_film(self) -> El { self.fg(Tone::WHITE).shadow(Color::BLACK.opacity(0.9), 1.0, 0.0, 0.0).shadow(Color::BLACK.opacity(0.6), 4.0, 0.0, 1.0) }
    #[track_caller]
    fn film_words(self) -> El { self.on_film().pad_x(8.0).min_height(50.0).content_shape(Shape::RECT) }
    #[track_caller]
    fn at_film_foot(self, layout: &PlayerLayout, shows_controls: bool) -> El {
        self.text_up_to(TextSize::XXX_LARGE).pad_leading(layout.side()).pad_bottom(if shows_controls { layout.dock_top() + 14.0 } else { layout.alone() }).fill_all(Align::BOTTOM_LEADING)
    }
}

/// From the top to what stands below the title and its labels.
pub fn under_labels(layout: &PlayerLayout, size: TextSize) -> f64 {
    layout.top() + if layout.is_compact() { 120.0 } else { 60.0 } + if layout.is_compact() && size > TextSize::X_LARGE { 16.0 } else { 0.0 }
}

/// A few words at the top of the film, about what a hand or a key just did.
#[derive(Clone, PartialEq)]
pub struct FilmTag { pub words: String, pub layout: PlayerLayout, pub icon: Option<Icon>, /// The top bar has that place then.
    pub shows_controls: bool }

impl View for FilmTag {
    fn body(&self, cx: &mut Cx) -> El {
        let (layout, size) = (self.layout, cx.text_size());
        let top = if self.shows_controls { under_labels(&layout, size) } else if layout.is_compact() { 136.0 } else { layout.top().max(18.0) };
        hstack(9.0, els![
            self.icon.map(|show| icon(show, 20.0)),
            text(self.words.clone()).lettering(15.0, Bold).line_limit(3).text_align(H::Center).fixed(false, true),
        ]).on_film().flex(Flexible { max_w: Some(440.0), min_h: Some(40.0), ..flexible() }).text_up_to(TextSize::XXX_LARGE)
            .pad_x(layout.side()).pad_top(top).fill_all(Align::TOP).allows_hit_testing(false)
            .on_change_initial(self.words.clone(), |_, words| announce(words))
    }
    fn same(&self, other: &Self) -> bool { self == other }
}

/// The film waits for more of itself.
pub struct FilmWaiting { pub model: Rc<PlayerModel>, pub layout: PlayerLayout, /// The play button is there, and turns by itself.
    pub shows_middle: bool }

impl View for FilmWaiting {
    fn body(&self, _: &mut Cx) -> El {
        let (model, layout) = (&self.model, self.layout);
        let y = if self.shows_middle { layout.middle() + layout.play() / 2.0 + 40.0 } else { layout.middle() };
        vstack(12.0, els![
            (!self.shows_middle).then(|| film_ring(RING.0, RING.1)),
            model.item.with(|item| item.magnet.is_some()).then(|| TorrentWait { model: model.clone() }.el()),
            model.waits_for_internet().then(|| text(tr!("You’re offline. Playback goes on by itself once you’re connected.")).lettering(14.0, Medium).text_align(H::Center)
                .fg(Tone::WHITE).shadow(Color::BLACK.opacity(0.6), 4.0, 0.0, 0.0).max_width(320.0)),
        ]).position(layout.size.w / 2.0, y).allows_hit_testing(false)
    }
}

/// How many people send it, and how fast.
struct TorrentWait { model: Rc<PlayerModel> }

impl View for TorrentWait {
    fn body(&self, _: &mut Cx) -> El {
        let (model, words) = (self.model.clone(), self.model.activity.with(|activity| activity.as_ref().map(|activity| activity.words.clone())));
        text(words.unwrap_or_else(|| tr!("Looking for people who share this"))).lettering(16.0, Regular).monospaced_digit().fg(Tone::WHITE)
            .task(move || { let model = model.clone(); async move { loop { model.refresh_activity().await; seconds(1.0).await } } })
    }
}

/// Something to know about this film, for a few seconds under the top bar.
pub struct FilmNote {
    pub words: String,
    pub layout: PlayerLayout,
    /// What the button says.
    pub button: String,
    /// Takes back what the words tell of, or does what they offer.
    pub undo: Option<Act>,
}

impl View for FilmNote {
    fn body(&self, cx: &mut Cx) -> El {
        let (theme, size, layout, can_undo) = (cx.theme(), cx.text_size(), self.layout, self.undo.is_some());
        let button = self.undo.clone().map(|undo| {
            underlined(self.button.clone(), 14.0).text_align(H::Center).pad_x(14.0).min_height(44.0).content_shape(Shape::RECT).press_button(move || undo())
        });
        hstack(0.0, els![
            text(self.words.clone()).lettering(14.0, Medium).line_spacing(2.0).text_align(if can_undo { H::Leading } else { H::Center }).pad_y(10.0),
            button,
        ]).fg(Tone::WHITE).pad_leading(14.0).pad_trailing(if can_undo { 0.0 } else { 14.0 }).back(ON_FILM, Shape::rounded(theme.still_corner)).max_width(440.0)
            .pad_x(layout.side()).pad_top(under_labels(&layout, size)).fill_all(Align::TOP).allows_hit_testing(can_undo)
            .on_change_initial(self.words.clone(), |_, words| announce(words))
    }
}

/// A word that is a button by the line below it.
#[track_caller]
pub fn underlined(words: String, size: f64) -> El {
    // The line stands as far below the letters as a font's own does.
    text(words).lettering(size, Bold).line_limit(1).overlay_at(Align::BOTTOM, Shape::RECT.el().height(1.0).offset(0.0, -1.0))
}

/// What the player is doing right now. Read once a second, and only while it is there.
pub struct StatisticsCard { pub model: Rc<PlayerModel>, pub layout: PlayerLayout }

impl View for StatisticsCard {
    fn body(&self, cx: &mut Cx) -> El {
        let (theme, size, layout, model) = (cx.theme(), cx.text_size(), self.layout, self.model.clone());
        let (rows, letters) = (model.info.with(|info| info.as_ref().map(|info| info.rows.clone())), if layout.is_big() { 15.0 } else { 14.0 });
        let is_there = rows.is_some();
        let rows = rows.unwrap_or_default();
        let (names, values) = rows.into_iter().map(|row| (text(row.name).lettering(letters, Regular).fg(FILM_MUTED).line_limit(1), text(row.value).lettering(letters, SemiBold).line_limit(1))).unzip();
        hstack(20.0, els![vstack(4.0, names).align(H::Leading), vstack(4.0, values).align(H::Leading)]).align(V::Top).monospaced_digit().fg(Tone::WHITE)
            .pad_x(16.0).pad_y(12.0).back(ON_FILM, Shape::rounded(theme.still_corner)).opacity(if is_there { 1.0 } else { 0.0 }).text_up_to(TextSize::XXX_LARGE)
            .pad_leading(layout.side()).pad_top(under_labels(&layout, size)).fill_all(Align::TOP_LEADING).allows_hit_testing(false)
            .task(move || { let model = model.clone(); async move { loop { model.refresh_info(); seconds(1.0).await } } })
    }
}

/// What is different from usual for a while. By itself, so that the pointer's every move doesn't build the whole player again.
pub struct WhileTag { pub companion: Rc<Companion>, pub fingers: Rc<Fingers>, pub layout: PlayerLayout, pub shows_controls: bool }

impl View for WhileTag {
    fn body(&self, cx: &mut Cx) -> El {
        // Why the picture isn't as good as it was promised.
        let (excuse, companion) = (cx.state(|| None::<String>), self.companion.clone());
        let tag = |words: String| FilmTag { words, layout: self.layout, icon: None, shows_controls: self.shows_controls }.el().transition(Transition::Opacity);
        // A hand or a key says something at the same place. A skip doesn't.
        let is_told = self.fingers.shown.with(Option::is_some) && self.fingers.skipped(1).is_none() && self.fingers.skipped(-1).is_none();
        let now = if is_told { None } else if companion.sleep.is_fading.get() { Some(tr!("Good night. Click for 10 more minutes.")) }
            else if companion.help.is_short.get() { Some(tr!("Subtitles for %lld seconds", count = companion.help.seconds.get())) }
            else { excuse.get().filter(|_| !self.fingers.is_locked.get()) };
        // This comes with the first picture.
        zstack(els![now.map(tag)]).task(move || {
            let companion = companion.clone();
            async move {
                let Some(words) = companion.showing().and_then(|showing| showing.take_excuse()) else { return };
                with_animation(Animation::ease_out(0.2), || excuse.set(Some(words)));
                seconds(4.0).await;
                with_animation(Animation::ease_out(0.2), || excuse.set(None));
            }
        })
    }
}

/// The film has stopped for someone who sleeps. A bright page would wake them.
pub struct SleepScreen { pub is_dark: bool, pub on_touch: Act }

impl View for SleepScreen {
    fn body(&self, _: &mut Cx) -> El {
        let on_touch = self.on_touch.clone();
        zstack(els![self.is_dark.then(|| color(Tone::BLACK).content_shape(Shape::RECT).button(move || on_touch()).accessibility_label(tr!("Good night. Click to go on.")).transition(Transition::Opacity))])
            .animation(Animation::ease_out(if self.is_dark { 1.5 } else { 0.3 }), self.is_dark)
    }
}

/// What is on, over the darkened film, once it has been paused for a while.
pub struct RestingFilm { pub about: FilmAbout, pub details: Option<std::sync::Arc<Details>>, /// The episode's id.
    pub video: Option<String>, pub layout: PlayerLayout }

impl RestingFilm {
    /// The episode's own, unless the viewer doesn't want to know anything about it yet.
    fn story(&self) -> Option<String> {
        let details = self.details.as_ref()?;
        let episode = details.videos.iter().find(|one| Some(&one.id) == self.video.as_ref() && one.number().is_some());
        let words = match episode { None => details.description.clone(), Some(episode) => episode.covered().overview.clone() };
        words.and_then(|words| HomeWords::story(&words))
    }
}

impl View for RestingFilm {
    fn body(&self, _: &mut Cx) -> El {
        let (layout, about, is_big) = (self.layout, &self.about, self.layout.is_big());
        let lead = if is_big && !layout.is_tall() { 90.0 } else { layout.side() + 6.0 };
        let width = (layout.size.w - 2.0 * lead).min(560.0);
        let logo = self.details.as_ref().and_then(|details| details.logo.clone());
        zstack(els![
            color(Tone::BLACK.opacity(0.62)),
            vstack(0.0, els![
                text(tr!("You’re watching")).lettering(16.0, Medium).fg(FILM_MUTED),
                TitleName::new(about.title.clone(), logo, if is_big { 62.0 } else { 40.0 }, width).el().pad_top(12.0).pad_bottom(if is_big { 20.0 } else { 12.0 }),
                about.detail.as_ref().map(|detail| text(PlayerWords::spelled(detail)).lettering(if is_big { 19.0 } else { 17.0 }, Bold).line_limit(2)),
                self.story().map(|story| text(story).lettering(16.0, Regular).line_spacing(2.5).fg(FILM_MUTED).line_limit(if layout.is_low() { 3 } else { 5 }).pad_top(9.0)),
            ]).align(H::Leading).fixed(false, true).width_at(width, H::Leading).pad_leading(lead).fill_width(H::Leading),
            text(tr!("Paused")).lettering(16.0, SemiBold).fg(FILM_MUTED).pad_trailing(layout.side() + 6.0).pad_bottom(layout.alone()).fill_all(Align::BOTTOM_TRAILING),
        ]).fg(Tone::WHITE).text_up_to(TextSize::XXX_LARGE).says(Says { is_whole: true, ..Says::default() })
            // A click goes to the film, and that ends this.
            .allows_hit_testing(false)
    }
}
