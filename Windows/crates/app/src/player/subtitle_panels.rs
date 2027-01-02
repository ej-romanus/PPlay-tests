//! When subtitles come, and a second language below the first.

use pplay_base::dates;
use pplay_logic::player::PlayerTrack;
use pplay_logic::player::controls::{PlayerLayout, PlayerPanel};
use pplay_logic::player::tracks::{FitState, Spoken, SubtitleTiming, ToldTrack, TrackOrder};

use crate::player::{InPanel, PanelBar, PanelShell, PickLine, PlayerState, act_line, step_line};
use crate::prelude::*;

/// When subtitles come, over the film, so that it can be heard at once whether it fits.
pub struct TimingBar { pub state: Rc<PlayerState>, pub layout: PlayerLayout }

impl View for TimingBar {
    fn body(&self, _: &mut Cx) -> El {
        let (state, model) = (&self.state, &self.state.model);
        let (delay, rate, timing) = model.choices.with(|choices| (choices.subtitle_delay, choices.subtitle_rate, choices.subtitle_timing()));
        let words = if rate != 1.0 { tr!("At the film’s speed") } else if delay == 0.0 { tr!("As in the file") } else if delay > 0.0 { tr!("Later than in the file") }
            else { tr!("Sooner than in the file") };
        let sign = if delay > 0.0 { "+" } else { "" };
        let fits = model.fitter.state.get();
        let bar = PanelBar::new(tr!("Subtitle timing"), state, self.layout).widest(460.0);
        let (steps, stops, starts, goes_back) = (state.clone(), state.clone(), state.clone(), state.clone());
        let lines = els![
            bar.head(),
            step_line(words, tr!("%@ s", format!("{sign}{}", dates::decimals(delay, 1, 1))), move |step| {
                steps.model.set_subtitle_delay(steps.model.choices.peek_with(|choices| choices.subtitle_delay) + step * 0.1);
                steps.touch();
            }),
            if fits == FitState::Looking {
                Some(act_line(tr!("Comparing with the film"), Icon::Clock, tr!("Stop"), move || { stops.model.stop_fitting_subtitles(); stops.touch() }))
            } else {
                model.can_fit_subtitles().then(|| act_line(tr!("Fit them to the film"), Icon::Clock, if fits == FitState::Fits { tr!("They fit") } else { String::new() }, move || {
                    starts.model.fit_subtitles(true);
                    starts.touch();
                }))
            },
            (timing != SubtitleTiming::default()).then(|| act_line(tr!("Back to how the file has them"), Icon::Refresh, "", move || { goes_back.model.put_subtitles_back(); goes_back.touch() })),
        ];
        bar.el(lines)
    }
}

/// A second language below the first, for someone who learns it.
pub struct SecondSubtitlesPanel { pub state: Rc<PlayerState>, pub layout: PlayerLayout }

struct Line { id: i64, name: String, note: String, is_on: bool, is_loading: bool }

impl View for SecondSubtitlesPanel {
    fn body(&self, cx: &mut Cx) -> El {
        let theme = cx.theme();
        // The lines in the order that they had when the panel opened, so that a click moves none of them.
        let order = cx.keep(|| {
            let lines = pplay_base::untracked(|| { let mut all = self.own(&[]); all.extend(self.added(&[])); all });
            lines.iter().map(|line| line.id).collect::<Vec<_>>()
        });
        let (own, added) = (self.own(&order), self.added(&order));
        // Only as long a list as this has to scroll by itself, and then only what is seen of it is made.
        let is_long = own.len() + added.len() > 8;
        let has_first = self.state.model.subtitles.with(|all| all.iter().any(|track| track.selected));
        let content = if !has_first {
            text(tr!("Choose the first ones before.")).lettering(16.0, Regular).fg(theme.muted).min_height(44.0)
        } else if is_long {
            scroll(Axis::Down, lazy_vstack(0.0, self.lines(&theme, own, added)).align(H::Leading).beside_scroll_bar()).el().bar_at_the_edge().fades_below()
        } else {
            vstack(0.0, self.lines(&theme, own, added)).align(H::Leading)
        };
        PanelShell::new(tr!("Second language"), &self.state, self.layout).note(Some(tr!("Smaller, and below the first."))).whole(is_long)
            .back(tr!("audio and subtitles"), PlayerPanel::Tracks).el(els![content])
    }
}

impl SecondSubtitlesPanel {
    fn lines(&self, theme: &Theme, own: Vec<Line>, added: Vec<Line>) -> Vec<El> {
        let has_added = !added.is_empty();
        let line = |line: Line| { let (state, id) = (self.state.clone(), line.id); PickLine::new(line.name, line.is_on, move || { state.model.select_second_subtitles(id); state.touch() }).note(line.note).loading(line.is_loading).el() };
        let has_none = self.state.model.subtitles.with(|all| !all.iter().any(|track| track.is_second));
        els![
            line(Line { id: 0, name: tr!("None"), note: String::new(), is_on: has_none, is_loading: false }),
            for_each(own, |line| line.id, &line),
            has_added.then(|| text(tr!("From your add-ons")).lettering(14.0, Bold).fg(theme.muted).pad_top(14.0).says(Says { role: Some(Role::Heading), ..Says::default() })),
            for_each(added, |line| line.id, &line),
        ]
    }

    fn sorted(&self, tracks: &[PlayerTrack], most: usize, order: &[i64]) -> Vec<PlayerTrack> {
        let wished = self.state.model.wishes.now().subtitles;
        let all: Vec<&PlayerTrack> = tracks.iter().collect();
        TrackOrder::sorted(&TrackOrder::for_second(&all, &wished, most), order).into_iter().cloned().collect()
    }

    /// The film's own and the viewer's files.
    fn own(&self, order: &[i64]) -> Vec<Line> {
        let tracks: Vec<PlayerTrack> = self.state.model.subtitles.with(|all| all.iter().filter(|track| track.label.addon.is_none() && !track.selected).cloned().collect());
        let told = ToldTrack::all(&tracks);
        self.sorted(&tracks, TrackOrder::FEW, order).into_iter().map(|track| {
            let (name, note) = told.get(&track.id).map_or_else(|| (track.name.clone(), String::new()), |told| (told.name.clone(), told.note.clone()));
            Line { id: track.id, name, note, is_on: track.is_second, is_loading: track.is_loading }
        }).collect()
    }

    /// Add-ons find hundreds of files, so a line stands for the best one of a language.
    fn added(&self, order: &[i64]) -> Vec<Line> {
        self.sorted(&self.state.model.second_from_addons(), 0, order).into_iter()
            .map(|track| Line { id: track.id, name: Spoken::name(&track.label.language).unwrap_or_else(|| tr!("Other")), note: String::new(), is_on: track.is_second, is_loading: track.is_loading })
            .collect()
    }
}
