//! Subtitles from the internet and from add-ons, by language and by where they are from. For a file or a link that nobody knows, or when
//! nothing there fits, the viewer names the film or series themselves.

use pplay_logic::player::Phase as FilmPhase;
use pplay_logic::player::PlaybackSettings;
use pplay_logic::player::controls::{PlayerLayout, PlayerPanel};
use pplay_logic::player::tracks::{FoundID, FoundLine, FoundList, ReleaseName, SearchState, SearchSubject, Spoken, SubtitleSearch};
use pplay_logic::anime::Site;
use pplay_logic::player::skips::VideoNumber;
use pplay_logic::search::PanelSearch;

use crate::player::{InPanel, PanelField, PanelShell, PickLine, PlayerState, act_line, panel_back, step_line, unique_films};
use crate::prelude::*;

pub struct FindSubtitlesPanel { pub state: Rc<PlayerState>, pub layout: PlayerLayout }

#[derive(Clone, Debug, PartialEq, Hash)]
enum Pick { Language(String), All }

/// What this panel keeps while it is open.
struct Opened {
    /// `None` until the viewer picks one.
    picked: Signal<Option<Pick>>,
    /// The name of a film or series.
    text: Signal<String>,
    /// From the file's name, until the viewer writes something else.
    year: Signal<Option<i64>>,
    titles: PanelSearch,
}

impl Opened {
    fn words(&self) -> String { self.text.with(|text| text.trim().to_owned()) }
    /// With the year of the film's file, which tells it from others that are called the same.
    fn wanted(&self) -> String {
        let words = self.words();
        match self.year.get() { Some(year) if !words.is_empty() => format!("{words} {year}"), _ => words }
    }
}

fn say(theme: &Theme, words: String) -> El { text(words).lettering(16.0, Regular).fg(theme.muted).flex(Flexible { max_w: Some(f64::INFINITY), min_h: Some(60.0), align: Align::LEADING, ..flexible() }) }

/// What is shown now: the viewer's own language, if there is anything in it.
fn shown(list: &FoundList, picked: Option<Pick>) -> Pick {
    if let Some(picked) = picked && (picked == Pick::All || list.languages.iter().any(|language| picked == Pick::Language(language.id.clone()))) { return picked }
    let mine = PlaybackSettings::subtitles();
    if list.languages.first().is_some_and(|language| language.id == mine) { Pick::Language(mine) } else { Pick::All }
}

/// - `is_mixed`: there are other languages beside it.
fn note(line: &FoundLine, is_mixed: bool) -> String {
    let language = if is_mixed && line.has_file_name { Spoken::name(&line.language) } else { None };
    [language, line.is_for_deaf.then(|| tr!("For the hard of hearing")), line.fits.words()].into_iter().flatten().collect::<Vec<_>>().join(" · ")
}

/// Each only once, and only those that a list of subtitles can know.
fn known(all: &[Poster]) -> Vec<Poster> {
    let is_known = |title: &Poster| {
        ["movie", "series"].contains(&title.r#type.as_str()) && VideoNumber::of(&TitleRef::from(title), None).is_some_and(|number| number.site != Site::Tmdb)
    };
    unique_films(all.iter().filter(|title| is_known(title)))
}

impl FindSubtitlesPanel {
    fn search(&self) -> Rc<SubtitleSearch> { self.state.companion.search.get() }
    fn is_seeking(&self, search: &SubtitleSearch) -> bool {
        search.state.get() == SearchState::Seeking || search.other.with(Option::is_none) && self.state.showing.as_ref().is_some_and(|showing| showing.found().is_seeking)
    }

    // Another title

    fn titles(&self, theme: &Theme, opened: &Rc<Opened>) -> El {
        let (found, is_done) = (known(&opened.titles.titles()), opened.titles.is_done(&opened.wanted()));
        let mut lines: Vec<El> = found.iter().map(|title| {
            let (state, search, opened, picked) = (self.state.clone(), self.search(), opened.clone(), title.clone());
            found_title(title, move || {
                let file = state.companion.file_name();
                let guess = (!search.knows_film()).then(|| ReleaseName::guess(&file));
                search.pick(&TitleRef::from(&picked), guess.as_ref().and_then(|guess| guess.season), guess.as_ref().and_then(|guess| guess.episode), &file);
                opened.text.set(String::new());
                opened.picked.set(None);
                state.is_writing.set(false);
                state.touch();
            }).id(format!("{}/{}", title.r#type, title.id))
        }).collect();
        if lines.is_empty() { lines.push(say(theme, if is_done { tr!("Nothing found") } else { tr!("Searching") })) }
        scroll(Axis::Down, lazy_vstack(0.0, lines).align(H::Leading).beside_scroll_bar()).el().bar_at_the_edge()
    }

    fn chosen(&self, theme: &Theme, opened: &Rc<Opened>, other: SearchSubject, is_stacked: bool) -> El {
        let (state, search) = (self.state.clone(), self.search());
        let steps = |words: String, value: i64, season: bool| {
            let (state, search) = (state.clone(), search.clone());
            step_line(words, value.to_string(), move |by| {
                let file = state.companion.file_name();
                if season { search.step(by as i64, 0, &file) } else { search.step(0, by as i64, &file) }
                state.touch();
            })
        };
        let (back, back_search, back_opened) = (state.clone(), search.clone(), opened.clone());
        vstack(0.0, els![
            hstack(8.0, els![
                text(other.name.clone()).lettering(16.0, Bold).line_limit(2).fill_width(H::Leading),
                search.knows_film().then(|| icon_button(tr!("Back to what plays"), Icon::Close, 18.0, move || {
                    back_search.forget_other(&back.companion.file_name());
                    back_opened.picked.set(None);
                    back.touch();
                }).fg(theme.muted)),
            ]),
            other.number.is_series.then(|| {
                let parts = els![
                    (!other.number.is_anime()).then(|| steps(tr!("Season"), other.number.season.unwrap_or(1), true)),
                    steps(tr!("Episode"), other.number.episode.unwrap_or(1), false),
                ];
                if is_stacked { vstack(0.0, parts) } else { hstack(34.0, parts) }
            }),
        ]).align(H::Leading)
    }

    // What there is

    fn subtitles(&self, theme: &Theme, opened: &Rc<Opened>, is_stacked: bool) -> El {
        let (model, search) = (&self.state.model, self.search());
        let is_other = search.other.with(Option::is_some);
        let list = model.subtitles.with(|all| search.found.with(|online| {
            FoundList::new(all, online, |track| model.file_of(track.id).map(|file| file.url), is_other, &PlaybackSettings::subtitles())
        }));
        if list.count() == 0 { return self.lack(theme, &search) }
        let shown = shown(&list, opened.picked.get());
        let languages = |as_chips: bool| {
            // Second, because at the end of a long list nobody would find it.
            let mut all: Vec<El> = list.languages.iter().map(|one| self.language(theme, opened, one.name.clone(), one.count, Pick::Language(one.id.clone()), &shown, as_chips)).collect();
            all.insert(all.len().min(1), self.language(theme, opened, tr!("Every language"), list.count(), Pick::All, &shown, as_chips));
            all
        };
        if is_stacked {
            group(els![
                scroll(Axis::Across, hstack(6.0, languages(true))).margins(Insets::new(0.0, 20.0, 0.0, 20.0)).no_bar().el().pad_x(-20.0),
                self.found(theme, &list, &shown),
            ])
        } else {
            hstack(34.0, els![scroll(Axis::Down, vstack(2.0, languages(false))).no_bar().el().width(196.0), self.found(theme, &list, &shown)]).align(V::Top)
        }
    }

    fn lack(&self, theme: &Theme, search: &Rc<SubtitleSearch>) -> El {
        if self.is_seeking(search) { return say(theme, tr!("OpenSubtitles and your add-ons are being asked.")) }
        if search.state.get() == SearchState::Failed {
            let (state, search) = (self.state.clone(), search.clone());
            return group(els![
                say(theme, tr!("OpenSubtitles didn’t answer.")),
                act_line(tr!("Try again"), Icon::Refresh, "", move || { search.look(&state.companion.file_name()); state.touch() }),
            ]);
        }
        say(theme, if !search.knows_film() && search.other.with(Option::is_none) { tr!("Write what the film or series is called to find its subtitles.") }
            else { tr!("Nobody has subtitles for this. Another name may have some.") })
    }

    #[allow(clippy::too_many_arguments)]
    fn language(&self, theme: &Theme, opened: &Rc<Opened>, name: String, count: usize, pick: Pick, shown: &Pick, is_chip: bool) -> El {
        let (is_on, state, opened, key) = (pick == *shown, self.state.clone(), opened.clone(), pick.clone());
        let act = move || { opened.picked.set(Some(pick.clone())); state.touch() };
        if is_chip { return chip(name, is_on, act).id(key) }
        hstack(8.0, els![
            chosen_tick(is_on, 16.0),
            text(name.clone()).lettering(15.0, SemiBold).text_align(H::Leading).fill_width(H::Leading),
            text(count.to_string()).lettering(15.0, Medium),
        ]).fg(if is_on { theme.background } else { theme.text }).pad_x(14.0).min_height(44.0)
            .when(is_on, |line| line.background(Shape::rounded(ChipFace::ROUND).fill(theme.text))).content_shape(Shape::RECT).press_button(act)
            .says(Says { label: Some(name.into()), value: Some(count.to_string().into()), role: Some(Role::Button), is_selected: is_on.then_some(true), is_whole: true, ..Says::default() }).id(key)
    }

    fn found(&self, theme: &Theme, list: &FoundList, shown: &Pick) -> El {
        let language = if let Pick::Language(language) = shown { Some(language.as_str()) } else { None };
        let lines = list.groups(language).into_iter().enumerate().flat_map(|(place, group)| {
            let head = text(if group.addon.is_empty() { tr!("From an add-on") } else { tr!("From %@", group.addon.clone()) }).lettering(14.0, Bold).fg(theme.muted)
                .pad_top(if place == 0 { 0.0 } else { 14.0 }).says(Says { role: Some(Role::Heading), ..Says::default() }).id(("head", group.addon.clone()));
            std::iter::once(head).chain(group.lines.into_iter().map(|line| {
                let (state, search, id) = (self.state.clone(), self.search(), line.id.clone());
                PickLine::new(line.name.clone(), line.is_on, move || {
                    state.touch();
                    match &id {
                        FoundID::Track(id) => state.model.select_subtitles(*id),
                        FoundID::Online(url) => {
                            if state.model.phase.peek() == FilmPhase::Opening { return }
                            let found = search.found.peek_with(|found| found.iter().find(|one| one.id() == url).map(|one| one.subtitle.for_player()));
                            if let Some(subtitle) = found { state.model.add(subtitle) }
                        }
                    }
                }).note(note(&line, *shown == Pick::All)).loading(line.is_loading).el().id(line.id)
            })).collect::<Vec<El>>()
        }).collect::<Vec<El>>();
        // Another language starts at its top again.
        scroll(Axis::Down, lazy_vstack(0.0, lines).align(H::Leading)).el().fill_width(H::Leading).id(shown.clone())
    }
}

impl View for FindSubtitlesPanel {
    fn body(&self, cx: &mut Cx) -> El {
        let (theme, core, search) = (cx.theme(), Core::shared(), self.search());
        let opened = cx.keep(|| {
            let opened = Opened { picked: Signal::new(None), text: Signal::new(String::new()), year: Signal::new(None), titles: PanelSearch::default() };
            // Its name is all there is to go on.
            if !search.knows_film() && search.other.peek_with(Option::is_none) {
                let guess = ReleaseName::guess(&self.state.companion.file_name());
                opened.text.set(guess.name);
                opened.year.set(guess.year);
            }
            opened
        });
        let is_stacked = self.layout.stacks_panels() || cx.text_size().is_accessibility();
        let words = opened.words();
        let (back, looks, writes) = (self.state.clone(), self.state.clone(), opened.clone());
        let file = self.state.companion.file_name();
        let (wanted, step) = (opened.wanted(), opened.titles.step(core));
        let (looked, sorted, look, sort) = (opened.clone(), opened.clone(), wanted.clone(), step.clone());
        PanelShell::new(tr!("Find subtitles"), &self.state, self.layout).whole(true).own_head(0.0).el(els![
            hstack(4.0, els![
                panel_back(tr!("Find subtitles"), &tr!("audio and subtitles"), move || back.open_panel(PlayerPanel::Tracks)),
                spacer(0.0),
                (words.is_empty() && self.is_seeking(&search)).then(|| text(tr!("Still looking")).lettering(14.0, Regular).fg(theme.muted)),
            ]).beside_close().as_panel_top(),
            // Anything that makes the panel over while the viewer writes takes the field away from them, so it is always here.
            PanelField { text: opened.text.bind(), prompt: tr!("Another film or series"), label: tr!("Search for another film or series"), is_writing: self.state.is_writing.state() },
            if words.is_empty() {
                group(els![search.other.get().map(|other| self.chosen(&theme, &opened, other, is_stacked)), self.subtitles(&theme, &opened, is_stacked)])
            } else { self.titles(&theme, &opened) },
        ]).task_id(wanted, move || { let (opened, words) = (looked.clone(), look.clone()); async move { opened.titles.look(&words, core).await } })
            .task_id(step, move || { let (opened, step) = (sorted.clone(), sort.clone()); async move { opened.titles.sort(step).await } })
            .on_change(opened.text.get(), move |_, now| if *now != ReleaseName::guess(&file).name { writes.year.set(None) })
            .on_appear(move || looks.companion.search.peek().look(&looks.companion.file_name()))
            // The page of Search asks again for its own words once it is on screen.
            .on_disappear(move || if core.search.peek_with(Option::is_some) { core.send(CoreCommand::CloseSearch {}) })
    }
}

/// A small poster with what it is, in a list over the film.
fn title_face(title: &Poster, about: Option<String>, end: Option<El>) -> El {
    hstack(13.0, els![
        TitlePicture::new(TitleRef::from(title), size(38.0, 57.0)).shape(ArtShape::SmallStill).without_name(),
        vstack(2.0, els![text(title.name.clone()).lettering(16.0, Medium).line_limit(2), about.map(|about| text(about).lettering(14.0, Regular).fg_muted())]).align(H::Leading).text_align(H::Leading).fill_width(H::Leading),
        end,
    ]).pad_y(5.0).content_shape(Shape::RECT)
}

fn found_title(title: &Poster, act: impl Fn() + 'static) -> El {
    let kind = if title.r#type == "series" { tr!("Series") } else { tr!("Film") };
    let about = [Some(kind), title.release.clone()].into_iter().flatten().filter(|one| !one.is_empty()).collect::<Vec<_>>().join(" · ");
    title_face(title, Some(about), None).press_button(act).says(Says { role: Some(Role::Button), is_whole: true, ..Says::default() })
}

/// A film that a click puts into the queue, or takes out of it.
pub fn queue_line(theme: &Theme, film: &Poster, is_in: bool, act: impl Fn() + 'static) -> El {
    let sign = icon(if is_in { Icon::Check } else { Icon::Plus }, 22.0).fg(if is_in { theme.ink } else { theme.text });
    title_face(film, film.release.clone().filter(|year| !year.is_empty()), Some(sign)).press_button(act).says(Says {
        role: Some(Role::Button), is_selected: is_in.then_some(true), is_whole: true, hint: Some(if is_in { tr!("Removes it from your queue") } else { tr!("Add to queue") }.into()), ..Says::default()
    })
}

trait Muted { fn fg_muted(self) -> El; }
impl Muted for El { #[track_caller] fn fg_muted(self) -> El { part(move |cx| self.clone().fg(cx.theme().muted)) } }
