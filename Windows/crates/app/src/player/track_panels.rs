//! What is heard, what is read, and what can be changed about both.

use std::cell::Cell;

use pplay_base::dates;
use pplay_logic::look::FormatBadge;
use pplay_logic::player::controls::{PlayerLayout, PlayerPanel, PlayerWords, SubtitleArea};
use pplay_logic::player::look::{SoundLook, SoundOutput, SoundSwitch};
use pplay_logic::player::tracks::{KeptTracks, ToldTrack, TrackOrder};
use pplay_logic::player::{Phase, PlayerTrack, SubtitleKind};

use crate::player::{LineTick, PanelShell, PlayerState, PulledSheet, panel_head, panel_parts, panel_switch, step_line, subtitle_sample, behind_samples};
use crate::prelude::*;

/// What is heard, what is read, and what can be changed about both, beside each other in one sheet from below. The film goes
/// on behind it, so its words are white in every theme.
pub struct TracksPanel { pub state: Rc<PlayerState>, pub layout: PlayerLayout, pub note: Option<String> }

#[derive(Clone, Copy, PartialEq, Eq, Hash)]
enum Part { Sounds, Subtitles, Settings }

impl Part {
    fn name(self) -> String { match self { Part::Sounds => tr!("Audio"), Part::Subtitles => tr!("Subtitles"), Part::Settings => tr!("Adjust") } }
}

/// What this panel keeps while it is open.
#[derive(Default)]
struct Opened {
    /// Stay as they are, so that no line moves away under a hand.
    sounds: Signal<Vec<i64>>,
    subtitles: Signal<Vec<i64>>,
    /// Then a list stays where it is.
    has_picked: Cell<bool>,
}

/// So that the film can still be seen through it. With less, small grey words can't be read over a white picture.
const SHADE: f64 = 0.72;
const SOLID: f64 = 0.92;

impl View for TracksPanel {
    fn body(&self, cx: &mut Cx) -> El {
        let (theme, white, state, layout) = (cx.theme(), cx.theme().on_panel(), self.state.clone(), self.layout);
        let opened = cx.keep(Opened::default);
        let (closes, sheet_closes) = (state.clone(), state.clone());
        let corner = if layout.is_big() { theme.panel_corner } else { (theme.panel_corner * 1.4).min(28.0) };
        let side = if layout.is_big() { if layout.size.w > 1000.0 { 90.0 } else { layout.side() } } else { layout.side() + 4.0 };
        let (sounds, texts) = (opened.clone(), opened.clone());
        let (hears, reads) = (state.clone(), state.clone());
        let audio: Vec<i64> = state.model.audio.with(|all| all.iter().map(|track| track.id).collect());
        // Without those of add-ons, which are only listed while they are chosen.
        let subtitles: Vec<i64> = state.model.subtitles.with(|all| all.iter().filter(|track| track.label.addon.is_none()).map(|track| track.id).collect());
        let sheet = TrackLists { state: state.clone(), layout, note: self.note.clone(), opened }.el().fg(white.text)
            .pad_x(side).pad_top(if layout.is_big() { 32.0 } else { 26.0 }).frame_at(layout.size.w, layout.tracks_height(), Align::TOP)
            // Beside its buttons, it doesn't close.
            .background(Shape::uneven(corner, 0.0, 0.0, corner).fill(Tone::BLACK.opacity(if theme.is_solid() { SOLID } else { SHADE })).on_tap(|| {}))
            .overlay_at(Align::TOP_TRAILING, icon_button(tr!("Close"), Icon::Close, 26.0, move || closes.close_panel()).fg(white.text)
                .pad_top(if layout.is_big() { 18.0 } else { 16.0 }).pad_trailing(if layout.is_big() { 24.0 } else { (layout.side() - 14.0).max(8.0) }))
            .on_change_initial(audio, move |_, _| sounds.sounds.set(hears.model.order_of_sounds()))
            .on_change_initial(subtitles, move |_, _| texts.subtitles.set(reads.model.order_of_subtitles(true)));
        PulledSheet { width: layout.size.w, close: Rc::new(move || sheet_closes.close_panel()), content: sheet }.el().fill_height(Align::BOTTOM)
            .says(Says { label: Some(tr!("Audio and subtitles").into()), ..Says::default() }).env(&THEME, white)
    }
}

struct TrackLists { state: Rc<PlayerState>, layout: PlayerLayout, note: Option<String>, opened: Rc<Opened> }

impl View for TrackLists {
    fn body(&self, cx: &mut Cx) -> El {
        // The list that shows where there is only room for one.
        let (theme, layout, chosen, is_huge) = (cx.theme(), self.layout, cx.state(|| Part::Subtitles), cx.text_size().is_accessibility());
        let (audio, listed) = (self.state.model.audio.get(), self.listed());
        let has_sound = !audio.is_empty();
        let (sound_is, text_is) = (chosen_id("sound", &audio), chosen_id("text", &listed));
        let (sounds, subtitles) = (self.sounds(&audio), self.subtitles(&listed));
        if layout.is_compact() && !is_huge && audio.len() + listed.len() > 8 {
            let part = chosen.get();
            let names = for_each([Part::Sounds, Part::Subtitles, Part::Settings].into_iter().filter(|part| *part != Part::Sounds || has_sound), |one| *one, |one| {
                let (is_on, state) = (one == part, self.state.clone());
                text(one.name()).lettering(18.0, Bold).line_limit(1).minimum_scale_factor(0.8).fg(if is_on { theme.text } else { theme.muted }).min_height(44.0)
                    .press_button(move || { chosen.set(one); state.touch() }).says(Says { is_selected: is_on.then_some(true), ..Says::default() })
            });
            return vstack(6.0, els![
                // Beside the way out.
                hstack(20.0, names).pad_trailing(40.0).pad_top(-11.0),
                match part {
                    Part::Sounds => { let mut all = sounds; all.push(self.sound_options()); self.list(audio.len(), sound_is, None, all).id(Part::Sounds) }
                    Part::Subtitles => self.list(listed.len(), text_is, None, subtitles).id(Part::Subtitles),
                    Part::Settings => self.list(0, None, None, self.settings(&theme)).id(Part::Settings),
                },
            ]).align(H::Leading);
        }
        if layout.is_compact() || is_huge {
            let block = |name: String, lines: Vec<El>| { let mut all = els![panel_head(name)]; all.extend(lines); vstack(0.0, all).align(H::Leading) };
            return scroll(Axis::Down, vstack(22.0, els![
                has_sound.then(|| { let mut all = sounds; all.push(self.sound_options()); block(tr!("Audio"), all) }),
                block(tr!("Subtitles"), subtitles),
                block(tr!("Adjust"), self.settings(&theme)),
            ]).align(H::Leading).pad_bottom(self.below())).el();
        }
        stack(Axis::Across, if layout.is_big() { 44.0 } else { 26.0 }, Align::TOP, els![
            has_sound.then(|| self.sound_column(audio.len(), sound_is, sounds)),
            column(tr!("Subtitles"), self.list(listed.len(), text_is, None, subtitles)),
            column(tr!("Adjust"), self.list(0, None, None, self.settings(&theme))),
        ])
    }
}

/// Each scrolls by itself, because one list is often much longer than the others.
fn column(name: String, list: El) -> El { vstack(6.0, els![panel_head(name), list]).align(H::Leading).fill_width(H::Leading) }

fn chosen_id(of: &str, all: &[PlayerTrack]) -> Option<String> { all.iter().find(|track| track.selected).map(|track| format!("{of} {}", track.id)) }

impl TrackLists {
    /// From the last line to the edge.
    fn below(&self) -> f64 { (self.layout.safe.bottom + 4.0).max(16.0) }

    /// Add-ons can find hundreds, so theirs have a panel of their own.
    fn listed(&self) -> Vec<PlayerTrack> { self.state.model.subtitles.with(|all| TrackOrder::listed(all).into_iter().cloned().collect()) }

    /// Opens at the line that is chosen, or it would look as if none were.
    /// - `ends_above`: how much room there is after its last line, if it isn't the edge's.
    #[track_caller]
    fn list(&self, count: usize, chosen: Option<String>, ends_above: Option<f64>, lines: Vec<El>) -> El {
        let (below, opened) = (ends_above.unwrap_or_else(|| self.below()), self.opened.clone());
        part(move |cx| {
            let scroller = cx.keep(Scroller::default);
            let (goes, opened, chosen) = (scroller.clone(), opened.clone(), chosen.clone());
            scroll(Axis::Down, vstack(0.0, lines.clone()).align(H::Leading).pad_bottom(below)).scroller(&scroller).el().task_id(count, move || {
                let (goes, opened, chosen) = (goes.clone(), opened.clone(), chosen.clone());
                async move {
                    millis(1).await;
                    if count > 6 && !opened.has_picked.get() && let Some(chosen) = chosen { goes.to_element(chosen, Unit::CENTER, None) }
                }
            })
        })
    }

    /// What can be changed about the sound stands below its tracks, and stays there when a dozen dubs have to scroll.
    fn sound_column(&self, count: usize, chosen: Option<String>, sounds: Vec<El>) -> El {
        let whole = { let mut all = sounds.clone(); all.push(self.sound_options()); vstack(0.0, all).align(H::Leading).pad_bottom(self.below()) };
        vstack(6.0, els![panel_head(tr!("Audio")), fits(Some(Axis::Down), els![
            whole,
            vstack(0.0, els![self.list(count, chosen, Some(0.0), sounds), self.sound_options().pad_bottom(self.below())]).align(H::Leading),
        ])]).align(H::Leading).fill_width(H::Leading)
    }

    // What is in them

    fn sounds(&self, audio: &[PlayerTrack]) -> Vec<El> {
        let (told, all) = (ToldTrack::all(audio), audio.iter().collect::<Vec<_>>());
        for_each(TrackOrder::sorted(&all, &self.opened.sounds.get()), |track| format!("sound {}", track.id), |track| {
            let told = told.get(&track.id);
            let note = [told.map(|told| told.note.clone()).unwrap_or_default(), if track.sound.is_separate { tr!("separate file") } else { String::new() }];
            let (state, opened, id) = (self.state.clone(), self.opened.clone(), track.id);
            TrackLine {
                text: told.map_or_else(|| track.name.clone(), |told| told.name.clone()), badge: track.sound.badge(), note: note.into_iter().filter(|one| !one.is_empty()).collect::<Vec<_>>().join(" · "),
                is_on: track.selected, leads_to: None, is_loading: false,
                act: Rc::new(move || { opened.has_picked.set(true); state.model.select_audio(id); state.touch() }),
            }.el()
        })
    }

    fn sound_options(&self) -> El { self.leads(tr!("Audio options"), self.sound_note(), Icon::Sound, PlayerPanel::Sound) }

    /// What is on, if anything is.
    fn sound_note(&self) -> String {
        let sound = self.state.model.choices.with(|choices| choices.sound.clone());
        let on: Vec<SoundSwitch> = SoundLook::switches().into_iter().filter(|one| (one.get)(&sound)).collect();
        if let [one] = &on[..] && sound.delay == 0.0 && sound.boost == 0.0 { return one.name.clone() }
        if sound.changes_sound() { tr!("On") } else { String::new() }
    }

    fn subtitles(&self, listed: &[PlayerTrack]) -> Vec<El> {
        let model = &self.state.model;
        let (told, all) = (ToldTrack::all(listed), listed.iter().collect::<Vec<_>>());
        let line = |text: String, note: String, is_on: bool, is_loading: bool, id: i64| {
            let (state, opened) = (self.state.clone(), self.opened.clone());
            TrackLine { text, badge: None, note, is_on, leads_to: None, is_loading, act: Rc::new(move || { opened.has_picked.set(true); state.model.select_subtitles(id); state.touch() }) }.el()
        };
        els![
            line(tr!("Off"), String::new(), !model.subtitles.with(|all| all.iter().any(|track| track.selected)), false, 0),
            // Before the film's own, because at the end of a long list nobody finds it. Its number depends on those, which aren't known before that.
            (model.phase.get() != Phase::Opening).then(|| self.leads(tr!("Find on the internet"), self.find_note(), Icon::Globe, PlayerPanel::FindSubtitles)),
            for_each(TrackOrder::sorted(&all, &self.opened.subtitles.get()), |track| format!("text {}", track.id), |track| {
                let told = told.get(&track.id);
                line(told.map_or_else(|| track.name.clone(), |told| told.name.clone()), told.map(|told| told.note.clone()).unwrap_or_default(), track.selected, track.is_loading, track.id)
            }),
        ]
    }

    /// A line that opens more of them.
    fn leads(&self, text: String, note: String, show: Icon, panel: PlayerPanel) -> El {
        let state = self.state.clone();
        TrackLine { text, badge: None, note, is_on: false, leads_to: Some(show), is_loading: false, act: Rc::new(move || state.open_panel(panel)) }.el()
    }

    /// What add-ons found. Nothing for a film that they aren't asked about.
    fn find_note(&self) -> String {
        let Some(showing) = &self.state.showing else { return String::new() };
        let found = showing.found();
        let (count, is_seeking) = (found.subtitles.len(), found.is_seeking);
        if count > 0 { tr!("%lld found", count = count as i64) } else if is_seeking { tr!("Looking") } else { String::new() }
    }

    fn settings(&self, theme: &Theme) -> Vec<El> {
        let (state, layout, model) = (&self.state, self.layout, &self.state.model);
        let choices = model.choices.get();
        let area = SubtitleArea::new(Some(model.shape.get()), layout.size, 0.0, choices.fills);
        let (is_upright, look) = (area.is_upright(), choices.subtitle_look.clone());
        let (shown, second) = model.subtitles.with(|all| (all.iter().find(|track| track.selected).cloned(), all.iter().find(|track| track.is_second).cloned()));
        let (more_subtitles, grows) = (model.subtitles.with(|all| all.len() > 1), state.clone());
        let (files, links) = (state.clone(), state.clone());
        els![
            shown.as_ref().filter(|shown| !layout.tracks_leave_subtitles() && look.shapes(shown.kind)).map(|shown| self.sample(theme, &area, shown.kind)),
            step_line(tr!("Size"), look.place(is_upright).size_words(), move |step| {
                let mut look = grows.model.choices.peek().subtitle_look;
                look.change(is_upright, |place| place.grow(step));
                grows.model.set_subtitle_look(look);
                grows.touch();
            }),
            self.go(tr!("Style and place"), look.style.name(), PlayerPanel::MoveSubtitles),
            self.go(tr!("Letters and colours"), if look.own.is_none() { String::new() } else { tr!("Changed") }, PlayerPanel::Letters),
            shown.is_some().then(|| self.go(tr!("Timing"), tr!("%@ s", dates::decimals(choices.subtitle_delay, 1, 1)), PlayerPanel::Timing)),
            (shown.is_some() && more_subtitles).then(|| {
                self.go(tr!("Second language"), second.map_or_else(|| tr!("None"), |second| PlayerWords::parts(&second.name).0.to_owned()), PlayerPanel::SecondSubtitles)
            }),
            (model.wishes.now().kept != KeptTracks::default()).then(|| self.go(tr!("Kept for this title"), String::new(), PlayerPanel::Kept)),
            // Its number depends on the film's own, which aren't known before that.
            (model.phase.get() != Phase::Opening).then(|| group(els![
                setting_line(tr!("Add a file"), String::new(), move || files.add_file()),
                setting_line(tr!("Add a link"), String::new(), move || links.asks_for_link.set(true)),
            ])),
            self.note.clone().map(|note| text(note).lettering(14.0, Regular).fg(theme.muted).fixed(false, true).pad_top(8.0)),
        ]
    }

    /// The film's own lines are behind the panel here, so another shows what a step does. It keeps its height, or the button would move away
    /// under the hand that holds it.
    fn sample(&self, theme: &Theme, area: &SubtitleArea, kind: SubtitleKind) -> El {
        let look = self.state.model.choices.with(|choices| choices.subtitle_look.clone());
        let scale = area.drawn(&look, kind, true).place(area.is_upright()).scale;
        subtitle_sample(tr!("That’s not an echo."), &look, area.picture(), scale).line_limit(1).fixed_size().fill_width(H::Center).height(72.0)
            .background(color(behind_samples())).clip_shape(Shape::rounded(theme.small_corner)).pad_y(6.0).accessibility_hidden(true)
    }

    fn go(&self, words: String, value: String, panel: PlayerPanel) -> El { let state = self.state.clone(); setting_line(words, value, move || state.open_panel(panel)) }
}

/// A track, with a tick before the one that is on.
struct TrackLine { text: String, /// What its sound is made of.
    badge: Option<FormatBadge>, note: String, is_on: bool, /// It is no track, but leads to more of them, with this in the place of the tick.
    leads_to: Option<Icon>, is_loading: bool, act: Act }

impl View for TrackLine {
    fn body(&self, cx: &mut Cx) -> El {
        let (theme, is_on, act) = (cx.theme(), self.is_on, self.act.clone());
        let says = [Some(self.text.clone()), self.badge.as_ref().map(|badge| badge.words.clone()), Some(self.note.clone())];
        let label = says.into_iter().flatten().filter(|one| !one.is_empty()).collect::<Vec<_>>().join(", ");
        let has_more = self.badge.is_some() || !self.note.is_empty();
        hstack(12.0, els![
            match self.leads_to { Some(show) => icon(show, 20.0), None => LineTick { size: 20.0, is_loading: self.is_loading }.el().opacity(if is_on { 1.0 } else { 0.0 }) },
            vstack(1.0, els![
                text(self.text.clone()).lettering(16.0, if is_on { Bold } else { Medium }).fg(if is_on || self.leads_to.is_some() { theme.text } else { theme.muted }),
                has_more.then(|| custom(Wrap { gap: 8.0, ..Wrap::default() }, els![
                    self.badge.as_ref().map(|badge| format_badge(badge, 13.0)),
                    (!self.note.is_empty()).then(|| text(self.note.clone()).lettering(13.0, Regular)),
                ]).fg(theme.muted)),
            ]).align(H::Leading).text_align(H::Leading),
        ]).pad_y(5.0).flex(Flexible { max_w: Some(f64::INFINITY), min_h: Some(46.0), align: Align::LEADING, ..flexible() }).content_shape(Shape::RECT).press_button(move || act())
            .says(Says {
                label: Some(label.into()), value: self.is_loading.then(|| tr!("Loading").into()), role: Some(Role::Button), is_selected: is_on.then_some(true), is_whole: true, ..Says::default()
            })
    }
}

/// Something to change, and how it is now.
#[track_caller]
fn setting_line(words: String, value: String, act: impl Fn() + 'static) -> El {
    let (words, value, act): (Rc<str>, Rc<str>, Act) = (words.into(), value.into(), Rc::new(act));
    part(move |cx| {
        let (theme, act) = (cx.theme(), act.clone());
        hstack(10.0, els![
            text(words.clone()).lettering(16.0, Medium).text_align(H::Leading), spacer(0.0),
            (!value.is_empty()).then(|| text(value.clone()).lettering(15.0, Medium).fg(theme.muted).line_limit(1)),
        ]).pad_y(5.0).min_height(46.0).content_shape(Shape::RECT).press_button(move || act())
            .says(Says { label: Some(words.clone()), value: (!value.is_empty()).then(|| value.clone()), role: Some(Role::Button), is_whole: true, ..Says::default() })
    })
}

/// How every film sounds here.
pub struct SoundPanel { pub state: Rc<PlayerState>, pub layout: PlayerLayout }

impl SoundPanel {
    fn words(&self, look: &SoundLook) -> String {
        let model = &self.state.model;
        let place = match model.sound_output.get() {
            SoundOutput::Speakers => tr!("these speakers"), SoundOutput::Bluetooth => tr!("Bluetooth"), SoundOutput::Wired => tr!("wired headphones"), SoundOutput::Screen => tr!("a TV or AirPlay"),
        };
        let kept = tr!("Every film sounds like this on %@.", place);
        if look.changes_sound() { return format!("{kept} {}", tr!("Dolby Atmos and DTS:X play as ordinary surround while one of these is on.")) }
        // Before they turn one on, and only for a film that has something to lose.
        let sound = model.audio.with(|all| all.iter().find(|track| track.selected).map(|track| track.sound.clone()));
        match sound.filter(|sound| sound.has_height) { Some(sound) => format!("{kept} {}", tr!("%@ plays as ordinary surround while one of these is on.", sound.height())), None => kept }
    }
}

impl View for SoundPanel {
    fn body(&self, cx: &mut Cx) -> El {
        let (theme, state) = (cx.theme(), self.state.clone());
        let (look, keeps_voices) = state.model.choices.with(|choices| (choices.sound.clone(), choices.keeps_voices));
        let change = { let state = state.clone(); Rc::new(move |change: &dyn Fn(&mut SoundLook)| { let mut look = state.model.choices.peek().sound; change(&mut look); state.model.set_sound(look); state.touch() }) };
        let switches = SoundLook::switches().into_iter().enumerate().map(|(at, one)| {
            let (change, set) = (change.clone(), one.set);
            panel_switch(one.name, None, one.note, (one.get)(&look), move |on| change(&|look| set(look, on))).id(at)
        }).collect();
        let (louder, later, voices) = (change.clone(), change, state.clone());
        PanelShell::new(tr!("Audio options"), &state, self.layout).back(tr!("audio and subtitles"), PlayerPanel::Tracks).el(els![panel_parts(self.layout, 44.0, switches, els![
            step_line(tr!("Louder"), if look.boost > 0.0 { format!("+{}", dates::percent(look.boost)) } else { tr!("Off") }, move |step| louder(&|look| look.boost_by(step * 0.1))),
            step_line(tr!("Audio delay"), tr!("%@ s", dates::decimals(look.delay, 2, 2)), move |step| later(&|look| look.delay_by(step * 0.05))),
            panel_switch(tr!("Natural voices at other speeds"), None, "", keeps_voices, move |on| { voices.model.set_keeps_voices(on); voices.touch() }),
            text(self.words(&look)).lettering(14.0, Regular).fg(theme.muted).fixed(false, true).pad_top(6.0),
        ])])
    }
}
