//! What comes after this episode or film, in an order that the viewer can change: the series' own episodes, and then the queue of films.

use pplay_logic::player::PlaybackSettings;
use pplay_logic::player::controls::{PlayerLayout, PlayerPanel};
use pplay_logic::player::next::AddFilmsPanel as Films;
use pplay_logic::search::PanelSearch;
use pplay_logic::shell::Showing;
use pplay_logic::title::{AlikeLibrary, AlikeTitle, MoreLikeThis, TitleWords};

use crate::player::{InPanel, PanelField, PanelShell, PlayerState, act_line, panel_head, panel_switch, queue_line, quiet};
use crate::prelude::*;

pub struct UpNextPanel { pub state: Rc<PlayerState>, pub showing: Rc<Showing>, pub layout: PlayerLayout }

/// How high a line of the list is.
const LINE: f64 = 56.0;

fn line(theme: &Theme, name: String, note: String, takes_out: impl Fn() + 'static) -> El {
    hstack(8.0, els![
        icon(Icon::Grip, 20.0).fg(theme.muted),
        vstack(2.0, els![text(name.clone()).lettering(16.0, Medium).line_limit(1), (!note.is_empty()).then(|| text(note).lettering(13.0, Regular).fg(theme.muted).line_limit(1))]).align(H::Leading)
            .fg(theme.text).fill_width(H::Leading),
        // Nothing in a list shows how to take a line out.
        icon_button(tr!("Remove %@ from the queue", name), Icon::Close, 18.0, takes_out).fg(theme.muted),
    ]).pad_x(8.0).height(LINE)
}

impl UpNextPanel {
    fn order(&self, theme: &Theme, episodes: Vec<Episode>, films: Vec<TitleRef>, has_names: bool) -> El {
        let (showing, state) = (&self.showing, &self.state);
        let first: Vec<(String, El)> = episodes.iter().map(|episode| {
            let words = [showing.series_of(episode), episode.number()].into_iter().flatten().collect::<Vec<_>>().join(", ");
            let (showing, state, id) = (showing.clone(), state.clone(), episode.id.clone());
            (episode.id.clone(), line(theme, TitleWords::name(&episode.covered_if(PlaybackSettings::hides_spoilers())), words, move || {
                let left = pplay_base::untracked(|| showing.upcoming()).into_iter().filter(|one| one.id != id).collect();
                showing.set_queue(Some(left));
                state.touch();
            }))
        }).collect();
        let second: Vec<(String, El)> = films.iter().map(|film| {
            let (showing, state, id) = (showing.clone(), state.clone(), film.id.clone());
            (film.id.clone(), line(theme, film.name.clone(), String::new(), move || { showing.waiting.remove(&id); state.touch() }))
        }).collect();
        let (moves, moved, puts, put) = (showing.clone(), state.clone(), showing.clone(), state.clone());
        scroll(Axis::Down, vstack(0.0, els![
            order_list(LINE, first, move |from, to| {
                let mut list = episodes.clone();
                let one = list.remove(from);
                list.insert(to, one);
                moves.set_queue(Some(list));
                moved.touch();
            }),
            has_names.then(|| panel_head(tr!("Then your queue")).fg(theme.text).pad_x(8.0).flex(Flexible { min_h: Some(LINE), max_w: Some(f64::INFINITY), align: Align::BOTTOM_LEADING, ..flexible() })),
            order_list(LINE, second, move |from, to| {
                // Counted before it is taken out, as a list of Apple's does.
                puts.waiting.move_shown(&films, &[from], if to > from { to + 1 } else { to });
                put.touch();
            }),
        ])).el()
    }
}

impl View for UpNextPanel {
    fn body(&self, cx: &mut Cx) -> El {
        let (theme, state, showing, _) = (cx.theme(), &self.state, &self.showing, self.state.setting_changes.get());
        let title = showing.title.get();
        let is_series = title.as_ref().is_some_and(TitleRef::is_series);
        let films: Vec<TitleRef> = showing.waiting.films().iter().filter(|film| title.as_ref().is_none_or(|title| title.id != film.id)).cloned().collect();
        let episodes = showing.upcoming();
        let name = if is_series { tr!("Up next") } else { tr!("Queue") };
        let (usual, usually, stays, stayed, adds) = (showing.clone(), state.clone(), showing.clone(), state.clone(), state.clone());
        // Both have a name only where both are there.
        let has_names = !episodes.is_empty() && !films.is_empty();
        let height = (episodes.len() + films.len() + usize::from(has_names)) as f64 * LINE;
        PanelShell::new(name.clone(), state, self.layout).note(is_series.then(|| tr!("The order of the episodes is only kept until you close the player."))).whole(true).own_head(0.0).el(els![
            hstack(8.0, els![
                panel_head(name), spacer(0.0),
                showing.queue.with(Option::is_some).then(|| quiet(tr!("Usual order"), 40.0, 14.0, move || { usual.set_queue(None); usually.touch() })),
            ]).beside_close().as_panel_top(),
            PlaybackSettings::plays_next().then(|| panel_switch(tr!("Play the next one by itself"), None, "", !showing.stays_here.get(), move |on| { stays.stays_here.set(!on); stayed.touch() })),
            if episodes.is_empty() && films.is_empty() {
                text(if is_series { tr!("Nothing plays after this one.") } else { tr!("Films that you add play after this one, one after the other.") })
                    .lettering(16.0, Regular).fg(theme.muted).fixed(false, true).min_height(60.0)
            } else {
                self.order(&theme, episodes, films, has_names).flex(Flexible { max_h: Some(height), ..flexible() })
            },
            act_line(tr!("Add films to the queue"), Icon::Plus, "", move || adds.open_panel(PlayerPanel::AddFilms)),
        ])
    }
}

/// Films to line up while another one plays: what waits in the library and what is like this one, or whatever the viewer looks for.
pub struct AddFilmsPanel { pub state: Rc<PlayerState>, pub showing: Rc<Showing>, pub layout: PlayerLayout }

/// Each only once.
pub fn unique_films<'a>(all: impl Iterator<Item = &'a Poster>) -> Vec<Poster> {
    let mut seen = rustc_hash::FxHashSet::default();
    all.filter(|title| seen.insert((title.r#type.clone(), title.id.clone()))).take(40).cloned().collect()
}

impl View for AddFilmsPanel {
    fn body(&self, cx: &mut Cx) -> El {
        let (theme, core, state, showing) = (cx.theme(), Core::shared(), &self.state, &self.showing);
        let (words, alike, search) = (cx.keep(|| Signal::new(String::new())), cx.state(Vec::<Poster>::new), cx.keep(PanelSearch::default));
        let wanted = words.with(|words| words.trim().to_owned());
        let playing = showing.title.with(|title| title.as_ref().map(|title| title.id.clone()));
        let (found, library) = (search.titles(), core.to_watch.with(|kept| kept.iter().map(Poster::from).collect::<Vec<Poster>>()));
        let alike_now = alike.get();
        let mut lines: Vec<El> = Films::parts((!wanted.is_empty()).then_some(&found), &library, &alike_now, playing.as_deref()).into_iter().flat_map(|(name, films)| {
            let head = name.map(|name| panel_head(name.clone()).pad_top(10.0).id(name));
            head.into_iter().chain(films.into_iter().map(|film| {
                let (showing, state, title) = (showing.clone(), state.clone(), TitleRef::from(film));
                queue_line(&theme, film, showing.waiting.holds(&film.id), move || { showing.waiting.toggle(title.clone()); state.touch() }).id(film.id.clone())
            })).collect::<Vec<El>>()
        }).collect();
        if lines.is_empty() {
            lines.push(text(Films::lack(&wanted, search.is_done(&wanted))).lettering(16.0, Regular).fg(theme.muted).flex(Flexible { max_w: Some(f64::INFINITY), min_h: Some(60.0), align: Align::LEADING, ..flexible() }));
        }
        let step = search.step(core);
        let (looks, sorts, look, sort, like) = (search.clone(), search.clone(), wanted.clone(), step.clone(), showing.clone());
        PanelShell::new(tr!("Add films"), state, self.layout).whole(true).back(tr!("Queue"), PlayerPanel::UpNext).el(els![
            // Anything that makes the panel over while the viewer writes takes the field away from them, so it is always here.
            PanelField { text: words.bind(), prompt: tr!("Search films"), label: tr!("Search films"), is_writing: self.state.is_writing.state() },
            scroll(Axis::Down, lazy_vstack(0.0, lines).align(H::Leading).beside_scroll_bar()).el().bar_at_the_edge(),
        ]).task_id(wanted, move || { let (search, words) = (looks.clone(), look.clone()); async move { search.look(&words, core).await } })
            .task_id(step, move || { let (search, step) = (sorts.clone(), sort.clone()); async move { search.sort(step).await } })
            .task_id(showing.details.with(Option::is_none), move || {
                let showing = like.clone();
                async move {
                    let (Some(title), Some(details)) = (showing.title.peek(), showing.details.peek()) else { return };
                    let known: Vec<Poster> = core.board.peek().iter().flat_map(|row| row.items.iter().cloned()).collect();
                    let found = AlikeLibrary::shared().titles(&AlikeTitle::of(&title, &details), &known).await;
                    alike.set(MoreLikeThis::shown(&found, &pplay_base::untracked(|| core.seen_titles())).into_iter().cloned().collect());
                }
            })
            // The page of Search asks again for its own words once it is on screen.
            .on_disappear(move || if core.search.peek_with(Option::is_some) { core.send(CoreCommand::CloseSearch {}) })
    }
}
