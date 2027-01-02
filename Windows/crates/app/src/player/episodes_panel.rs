//! The series' episodes over the film, to go to another one.

use pplay_logic::player::PlaybackSettings;
use pplay_logic::player::controls::PlayerLayout;
use pplay_logic::player::next::EpisodesPanel as Words;
use pplay_logic::shell::Showing;
use pplay_logic::core::{Details, Episode};
use pplay_logic::title::{EpisodeRow as RowSizes, Season};
use std::sync::Arc;

use crate::player::{InPanel, PanelField, PanelShell, PlayerState};
use crate::prelude::*;
use crate::title::{EpisodeRow, SeasonMenu};

pub struct EpisodesPanel { pub state: Rc<PlayerState>, pub showing: Rc<Showing>, pub title: TitleRef, pub details: Arc<Details>, pub layout: PlayerLayout }

fn shown(seasons: &[Season], picked: Option<Option<i64>>, current: Option<&str>) -> Option<Season> {
    if let Some(picked) = picked && let Some(season) = seasons.iter().find(|season| season.number == picked) { return Some(season.clone()) }
    seasons.iter().find(|season| season.episodes.iter().any(|episode| Some(episode.id.as_str()) == current)).or(seasons.first()).cloned()
}

impl EpisodesPanel {
    /// Only the one that plays says what happens in it, or a card would have room for three of them.
    fn rows(&self, season: &Season, open: &Arc<Title>, scroller: &Scroller) -> El {
        // The one that plays.
        let current = self.title.video.clone();
        let is_current = |episode: &Episode| Some(&episode.id) == current.as_ref();
        let high = season.episodes.len() as f64 * 89.0 + if season.episodes.iter().any(|episode| is_current(episode) && episode.story().is_some()) { 50.0 } else { -14.0 };
        let rows = season.episodes.iter().map(|episode| {
            let (is_playing, wanted, later, state, showing) = (is_current(episode), episode.clone(), episode.clone(), self.state.clone(), self.showing.clone());
            let row = EpisodeRow {
                episode: episode.covered_if(PlaybackSettings::hides_spoilers()).into_owned(), title: self.title.clone(), open: open.clone(), is_playing, tells: is_playing, size: RowSizes::SMALL, says_download: false, says_number: false,
            };
            row.el().press_button(move || if is_playing { state.close_panel() } else { state.companion.go_on(&wanted) }).disabled(episode.upcoming)
                .context_menu(move || {
                    if later.upcoming || is_playing { return Vec::new() }
                    let (showing, later) = (showing.clone(), later.clone());
                    vec![MenuItem::new(tr!("Play after this one"), move || showing.play_next(&later)).icon(icon(Icon::Next, 18.0))]
                })
                .says(Says { hint: (!is_playing).then(|| tr!("Plays it").into()), is_selected: is_playing.then_some(true), role: Some(Role::Button), is_whole: true, ..Says::default() })
                .id(episode.id.clone())
        }).collect();
        scroll(Axis::Down, lazy_vstack(14.0, rows).align(H::Leading).beside_scroll_bar()).scroller(scroller).el().bar_at_the_edge()
            // It is as narrow as on a phone, whatever is around it.
            .env(&MEASURES, Measures::new(size(390.0, 844.0), Insets::default())).flex(Flexible { max_h: Some(high), ..flexible() })
    }
}

impl View for EpisodesPanel {
    fn body(&self, cx: &mut Cx) -> El {
        let (theme, wanted, picked, scroller) = (cx.theme(), cx.keep(|| Signal::new(String::new())), cx.state(|| None::<Option<i64>>), cx.keep(Scroller::default));
        let (videos, words, current) = (&self.details.videos, wanted.get(), self.title.video.clone());
        let (has_field, seasons) = (Words::has_field(videos), Rc::new(Season::all(videos)));
        let open = Arc::new(Title { details: Some((*self.details).clone()), ..Title::default() });
        let lists = match Words::found(&words, videos, PlaybackSettings::hides_spoilers()) {
            Some(found) if found.is_empty() => text(tr!("No episode like that")).lettering(16.0, Regular).fg(theme.muted).flex(Flexible { max_w: Some(f64::INFINITY), min_h: Some(80.0), align: Align::LEADING, ..flexible() }),
            Some(found) => self.rows(&Season { number: None, episodes: found.into_iter().cloned().collect() }, &open, &scroller).id(words),
            None => match shown(&seasons, picked.get(), current.as_deref()) {
                None => empty(),
                Some(season) => {
                    let number = season.number;
                    let menu = SeasonMenu { season: season.clone(), seasons: seasons.clone(), size: 20.0, pick: Rc::new(move |number| picked.set(Some(number))), mark: None }.el();
                    let (list, current) = (scroller.clone(), current.clone());
                    group(els![
                        // Below a field it is a line of its own.
                        if has_field { menu } else { menu.as_panel_top() },
                        // Another season starts at its first episode again.
                        self.rows(&season, &open, &scroller).on_appear(move || if let Some(current) = &current { list.to_element(current, Unit::CENTER, None) }).id(("season", number)),
                    ])
                }
            },
        };
        // Anything that makes the panel over while the viewer writes takes the field away from them, so it stays outside.
        PanelShell::new(tr!("Episodes"), &self.state, self.layout).whole(true).own_head(if has_field { 11.0 } else { 0.0 }).el(els![
            has_field.then(|| PanelField { text: wanted.bind(), prompt: tr!("Name or number"), label: tr!("Search episodes"), is_writing: self.state.is_writing.state() }.el().beside_close()),
            lists,
        ])
    }
}
