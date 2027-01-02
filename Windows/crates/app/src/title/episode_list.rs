//! The episodes of a series on its page: the season's name with the menu of the others, and the season's episodes.

use std::cell::RefCell;
use std::sync::Arc;

use pplay_logic::downloads::Downloads;
use crate::prelude::*;
use crate::search::SearchField;
use crate::title::title_download::standing;
use crate::title::{SeasonDownloadButton, TitleDownload, slow_line};
use pplay_logic::core::Episode;
use pplay_logic::pictures::WantedStill;
use pplay_logic::player::PlaybackSettings;
use pplay_logic::player::next::EpisodesPanel;
use pplay_logic::title::{EpisodeAct, EpisodeList as Listing, EpisodePart, EpisodeRow as RowSizes, EpisodeText as TextFacts, MenuAct, Season, TitleWords};

/// The episodes of one season, and a menu with the others. A series can have a thousand, so only what is in view is made.
pub struct EpisodeList {
    pub title: TitleRef,
    /// The title as the core has it, with its details.
    pub open: Arc<Title>,
    /// The list opens at this one: what Play starts, or what the viewer waits for.
    pub next: Option<String>,
    pub is_wide: bool,
    pub play: Rc<dyn Fn(&Episode)>,
    pub choose: Rc<dyn Fn(&Episode)>,
    pub tell: Rc<dyn Fn(CoreCommand)>,
    /// `None` for an episode that isn't out yet.
    pub download: Rc<dyn Fn(&Episode) -> Option<TitleDownload>>,
    pub season_download: Rc<dyn Fn(&Season) -> SeasonDownloadButton>,
    /// The field that looks for an episode is there, which needs Return and Escape for itself: Swift's `.takesKeys`.
    pub has_field: Bind<bool>,
}

/// What can be done with an episode. Always the last ones that the page gave, so that a card doesn't have to be made again for new ones.
struct Acts { play: Rc<dyn Fn(&Episode)>, choose: Rc<dyn Fn(&Episode)>, tell: Rc<dyn Fn(CoreCommand)>, download: Rc<dyn Fn(&Episode) -> Option<TitleDownload>> }

type SharedActs = Rc<RefCell<Acts>>;

/// The seasons of a title, sorted once for each time that it changes.
#[derive(Default)]
struct Sorted(RefCell<Option<(Arc<Title>, Rc<Vec<Season>>)>>);

impl Sorted {
    fn of(&self, open: &Arc<Title>) -> Rc<Vec<Season>> {
        if let Some((known, seasons)) = &*self.0.borrow() && Arc::ptr_eq(known, open) { return seasons.clone() }
        let seasons = Rc::new(open.details.as_ref().map(|details| Season::all(&details.videos)).unwrap_or_default());
        *self.0.borrow_mut() = Some((open.clone(), seasons.clone()));
        seasons
    }
}

/// What all cards or rows of a list have in common.
#[derive(Clone)]
struct Shown { title: TitleRef, open: Arc<Title>, acts: SharedActs, hides_spoilers: bool, /// Its season too, among episodes of others.
    is_found: bool }

impl View for EpisodeList {
    fn body(&self, cx: &mut Cx) -> El {
        let (theme, measures, list) = (cx.theme(), cx.measures(), (*cx.keep(|| Rc::new(Listing::default()))).clone());
        let acts = (*cx.keep(|| Rc::new(RefCell::new(self.acts())))).clone();
        *acts.borrow_mut() = self.acts();
        let seasons = cx.keep(Sorted::default).of(&self.open);
        let next = self.next.as_deref();
        let (Some(season), Some(details)) = (list.shown(&seasons, next), &self.open.details) else {
            return text(tr!("No episodes yet")).lettering(16.0, Regular).fg(theme.muted).pad_x(measures.margin())
        };
        let (wanted, hides_spoilers) = (list.wanted.get(), PlaybackSettings::hides_spoilers());
        let found = wanted.as_ref().and_then(|wanted| EpisodesPanel::found(wanted, &details.videos, hides_spoilers));
        let shown = Shown { title: self.title.clone(), open: self.open.clone(), acts: acts.clone(), hides_spoilers, is_found: found.is_some() };
        // Whoever hears the page gets the same from each episode's actions.
        let explains = list.explains_menu && !MainWindow::shared().system().reads_aloud;
        let head = if wanted.is_none() { self.head(cx, &list, season, &seasons) } else { FindField { list: list.clone() }.el() };
        let below = match found {
            Some(found) => els![self.results(cx, found.into_iter().take(Listing::MANY).cloned().collect(), &shown, wanted)],
            None => els![self.list(cx, &list, season, &shown), explains.then(|| remark(Listing::hint()))],
        };
        let under_film = cx.is_under_film();
        let (follows, open, has_field) = (list.clone(), self.open.clone(), self.has_field.clone());
        vstack(if self.is_wide { 16.0 } else { 15.0 }, els![head, below]).align(H::Leading).fill_width(H::Leading)
            .on_change_initial((self.next.clone(), under_film), move |_, (next, under_film)| if let Some(details) = &open.details { follows.follow(next.as_deref(), *under_film, &details.videos) })
            .on_change(list.wanted.with(Option::is_some), move |_, is| has_field.set(*is))
    }
}

impl EpisodeList {
    fn acts(&self) -> Acts { Acts { play: self.play.clone(), choose: self.choose.clone(), tell: self.tell.clone(), download: self.download.clone() } }

    fn list(&self, cx: &mut Cx, list: &Rc<Listing>, season: &Season, shown: &Shown) -> El {
        let (parts, next, is_still, goes_on) = (season.parts(), self.next.as_deref(), cx.reduces_motion(), list.goes_on.get());
        let part = parts.as_ref().and_then(|parts| list.part(season, parts, next)).cloned();
        // What can be done for the whole season still means all of it.
        let episodes: Rc<[Episode]> = part.as_ref().map_or(&season.episodes[..], |part| &season.episodes[part.places.clone()]).into();
        let strip = parts.zip(part.clone()).map(|(parts, part)| {
            let (list, season) = (list.clone(), season.clone());
            PartStrip { parts: parts.into(), part, pick: Rc::new(move |part| list.pick_part(&season, part)) }.el()
        });
        let content = if self.is_wide {
            // Another part of it starts at its first episode again too.
            EpisodeStrip { shown: shown.clone(), first: self.first(season, &episodes), episodes, next: self.next.clone(), goal: list.goal.state() }.el()
                .id(part.as_ref().map(EpisodePart::id))
        } else {
            self.rows(cx, list, season, episodes, shown)
        };
        vstack(if self.is_wide { 16.0 } else { 15.0 }, els![
            strip,
            // One on the other while they change. The page goes to its new height at once, and only the lists move.
            zstack(els![
                // Another season starts at its first episode again.
                group(els![content]).transition(season_change(goes_on, is_still)).id(season.number),
            ]).align(Align::TOP_LEADING).animation(Animation::ease_out(0.24), season.number),
        ]).align(H::Leading)
    }

    fn head(&self, cx: &mut Cx, list: &Rc<Listing>, season: &Season, seasons: &Rc<Vec<Season>>) -> El {
        let (theme, measures, is_large, is_wide) = (cx.theme(), cx.measures(), cx.text_size().is_accessibility(), self.is_wide);
        let mut download = (self.season_download)(season);
        if !is_wide && !is_large { download.outset = 11.0 }
        let (picks, from, others, tell) = (list.clone(), season.clone(), seasons.clone(), self.tell.clone());
        let menu = SeasonMenu {
            season: season.clone(), seasons: seasons.clone(), size: measures.row_head(), pick: Rc::new(move |number| picks.pick(number, &from, &others)),
            mark: Some(Rc::new(move |season| if let Some(command) = Listing::mark_season(season) { tell(command) })),
        };
        let muted = theme.muted;
        let count = |words: String| rolling(words, Some(season.number)).lettering(if is_wide { 15.0 } else { 14.0 }, Regular).fg(muted);
        let has_many = self.open.details.as_ref().is_some_and(|details| details.videos.len() > Listing::MANY);
        let find = has_many.then(|| { let list = list.clone(); icon_button(tr!("Search episodes"), Icon::Search, 22.0, move || list.wanted.set(Some(String::new()))).fg(theme.text) });
        let parts = els![
            menu,
            (!is_wide && !is_large).then(|| spacer(0.0)),
            // The menu has the range too, so that goes first where there is little room.
            fits(Some(Axis::Across), els![season.range().map(|_| count(season.count_and_range())), count(season.count())]),
            hstack(4.0, els![find, download]),
        ];
        if is_large { vstack(0.0, parts).align(H::Leading) } else { hstack(16.0, parts) }.pad_x(measures.margin())
    }

    // MARK: Looking for one

    fn results(&self, cx: &mut Cx, found: Rc<[Episode]>, shown: &Shown, wanted: Option<String>) -> El {
        let (theme, measures) = (cx.theme(), cx.measures());
        if found.is_empty() {
            return text(tr!("No episode like that")).lettering(16.0, Regular).fg(theme.muted)
                .flex(Flexible { max_w: Some(INF), min_h: Some(if self.is_wide { EpisodeCard::still(&measures).h } else { 80.0 }), align: Align::TOP_LEADING, ..flexible() }).pad_x(measures.margin())
        }
        if self.is_wide {
            let tells = Listing::tells(&found);
            return strip_out(0.0, Some(EpisodeCard::still(&measures).w), cards(shown, &found, None, tells)).id(wanted)
        }
        lazy_vstack(row_gap(cx), for_each(found.iter().cloned(), |episode| episode.id.clone(), |episode| EpisodeLine { shown: shown.clone(), episode, is_first: false }.el())).align(H::Leading).pad_x(measures.margin())
    }

    // MARK: The episodes

    /// The one that nothing comes before, where it is among these.
    fn first(&self, season: &Season, episodes: &[Episode]) -> Option<String> { episodes.first().filter(|first| Listing::begins(first, season)).map(|first| first.id.clone()) }

    fn rows(&self, cx: &mut Cx, list: &Rc<Listing>, season: &Season, episodes: Rc<[Episode]>, shown: &Shown) -> El {
        let (hidden, first) = (list.hidden(season, &episodes, self.next.as_deref()), self.first(season, &episodes));
        let earlier = (hidden > 0).then(|| {
            let (list, season) = (list.clone(), season.clone());
            ThemeButton::new(ButtonLook::Quiet).height(44.0).fills().button(move || list.show_earlier(&season), caption(tr!("Show %lld earlier episodes", count = hidden as i64), Icon::Up, 18.0))
        });
        lazy_vstack(row_gap(cx), els![
            earlier,
            for_each(episodes.iter().skip(hidden).cloned(), |episode| episode.id.clone(), |episode| EpisodeLine { is_first: first.as_ref() == Some(&episode.id), shown: shown.clone(), episode }.el()),
        ]).align(H::Leading).pad_x(cx.measures().margin())
    }
}

fn row_gap(cx: &mut Cx) -> f64 { if EpisodeRow::still_of(cx) == RowSizes::SMALL { 15.0 } else { 20.0 } }

/// In the place of the season's name, and as high.
struct FindField { list: Rc<Listing> }

impl View for FindField {
    fn body(&self, cx: &mut Cx) -> El {
        let (list, is_writing, margin) = (self.list.clone(), cx.state(|| false), cx.measures().margin());
        let (read, write, entered, left, cancelled, escaped) = (list.clone(), list.clone(), list.clone(), list.clone(), list.clone(), list);
        // What the field says while it goes away doesn't bring it back.
        let words = Bind::new(move || read.wanted.get().unwrap_or_default(), move |words| write.typed(words));
        let field = SearchField {
            prompt: tr!("Name or number").into(), label: tr!("Search episodes").into(), leave: Some(Rc::new(move || left.wanted.set(None))),
            ..SearchField::new(words, is_writing.bind(), move || if entered.entered() { is_writing.set(false) })
        };
        hstack(8.0, els![
            field.el().pad_y(-4.0),
            word_button(tr!("Cancel"), 16.0, move || cancelled.wanted.set(None)).on_shortcut(Shortcut::new(Key::Escape), move || escaped.wanted.set(None)),
        ]).max_width_at(560.0, Align::LEADING).pad_x(margin).task(move || async move { is_writing.set(true) })
    }
    fn same(&self, other: &Self) -> bool { Rc::ptr_eq(&self.list, &other.list) }
}

/// The cards of a season or of a part of it. It opens at the one that comes next.
struct EpisodeStrip { shown: Shown, episodes: Rc<[Episode]>, /// Nothing comes before it.
    first: Option<String>, next: Option<String>, goal: State<Option<String>> }

impl View for EpisodeStrip {
    fn body(&self, cx: &mut Cx) -> El {
        let (row, width) = (cx.keep(Scroller::default), EpisodeCard::still(&cx.measures()).w);
        let (start, moved, next, episodes) = (row.clone(), row.clone(), self.next.clone(), self.episodes.clone());
        strip_with(&row, width, cards(&self.shown, &self.episodes, self.first.as_deref(), Listing::tells(&self.episodes)))
            .on_appear(move || if let Some(next) = next.as_ref().filter(|next| episodes.first().is_some_and(|first| first.id != **next)) { start.to_element(next, Unit::LEADING, None) })
            // Under a film that is going away, so nobody sees it jump.
            .on_change(self.goal.get(), { let episodes = self.episodes.clone(); move |_, goal| {
                if let Some(goal) = goal.as_ref().filter(|goal| episodes.iter().any(|one| one.id == **goal)) { moved.to_element(goal, Unit::LEADING, None) }
            } })
    }
}

/// - `tells`: one of them has a story. Then every card keeps the room, or the page would move each time one that has a story comes into view.
fn cards(shown: &Shown, episodes: &Rc<[Episode]>, first: Option<&str>, tells: bool) -> Vec<El> {
    for_each(episodes.iter().cloned(), |episode| episode.id.clone(), |episode| EpisodeTile { is_first: first == Some(episode.id.as_str()), shown: shown.clone(), episode, tells }.el())
}

/// A card that plays its episode.
struct EpisodeTile { shown: Shown, episode: Episode, is_first: bool, tells: bool }

impl View for EpisodeTile {
    fn body(&self, _: &mut Cx) -> El {
        let card = EpisodeCard {
            episode: self.episode.covered_if(self.shown.hides_spoilers).into_owned(), title: self.shown.title.clone(), open: self.shown.open.clone(), is_playing: false, tells: self.tells,
            says_download: true, says_number: self.shown.is_found,
        };
        button(&self.shown, &self.episode, self.is_first, card.el())
    }
    fn same(&self, other: &Self) -> bool { (self.is_first, self.tells) == (other.is_first, other.tells) && self.episode == other.episode && self.shown.same(&other.shown) }
}

/// A row that plays its episode.
struct EpisodeLine { shown: Shown, episode: Episode, is_first: bool }

impl View for EpisodeLine {
    fn body(&self, cx: &mut Cx) -> El {
        let row = EpisodeRow {
            episode: self.episode.covered_if(self.shown.hides_spoilers).into_owned(), title: self.shown.title.clone(), open: self.shown.open.clone(), is_playing: false, tells: true,
            size: EpisodeRow::still_of(cx), says_download: true, says_number: self.shown.is_found,
        };
        button(&self.shown, &self.episode, self.is_first, row.el())
    }
    fn same(&self, other: &Self) -> bool { self.is_first == other.is_first && self.episode == other.episode && self.shown.same(&other.shown) }
}

impl Shown {
    fn same(&self, other: &Shown) -> bool {
        (self.hides_spoilers, self.is_found) == (other.hides_spoilers, other.is_found) && self.title == other.title && Arc::ptr_eq(&self.open, &other.open) && Rc::ptr_eq(&self.acts, &other.acts)
    }

    fn play(&self, episode: &Episode) { let act = self.acts.borrow().play.clone(); act(episode) }
    fn choose(&self, episode: &Episode) { let act = self.acts.borrow().choose.clone(); act(episode) }
    fn tell(&self, command: CoreCommand) { let act = self.acts.borrow().tell.clone(); act(command) }

    fn run(&self, act: EpisodeAct, episode: &Episode) {
        match act {
            EpisodeAct::Play => self.play(episode),
            EpisodeAct::Choose => self.choose(episode),
            EpisodeAct::Mark => self.tell(Listing::mark(episode)),
            EpisodeAct::MarkUpTo => self.tell(Listing::mark_up_to(episode)),
        }
    }
}

#[track_caller]
fn button(shown: &Shown, episode: &Episode, is_first: bool, label: El) -> El {
    let (one, two, three) = ((shown.clone(), episode.clone()), (shown.clone(), episode.clone()), (shown.clone(), episode.clone()));
    // Without these, a screen reader only gets to them through the menu.
    let actions = Listing::menu(episode, true).into_iter().filter(|line| line.act != EpisodeAct::Play).map(|line| {
        let (shown, episode) = three.clone();
        (Rc::from(line.name), Rc::new(move || shown.run(line.act, &episode)) as Act)
    }).collect();
    // Now and then there is a copy before the day. The list of sources says calmly when there is none.
    label.press_button(move || { let (shown, episode) = &one; if episode.upcoming { shown.choose(episode) } else { shown.play(episode) } })
        .says(Says { hint: Some(Listing::spoken_hint(episode).into()), actions, ..Says::default() })
        .context_menu(move || {
            let (shown, episode) = &two;
            let mut lines: Vec<MenuItem> = Listing::menu(episode, is_first).into_iter().map(|line| {
                let (shown, episode) = two.clone();
                MenuItem::new(line.name, move || { Listing::learned(); shown.run(line.act, &episode) }).icon(icon(icon_of(line.icon), 18.0))
            }).collect();
            let download = { let download = shown.acts.borrow().download.clone(); download(episode) };
            if let Some(download) = download {
                let action = download.action();
                lines.push(MenuItem::new(action.name, move || { Listing::learned(); download.act() }).icon(icon(icon_of(action.icon), 18.0)));
            }
            lines
        })
}

/// The parts of a long season beside each other.
pub struct PartStrip { pub parts: Rc<[EpisodePart]>, pub part: EpisodePart, pub pick: Rc<dyn Fn(&EpisodePart)> }

impl View for PartStrip {
    fn body(&self, cx: &mut Cx) -> El {
        let (margin, row, now) = (cx.measures().margin(), cx.keep(Scroller::default), self.part.id());
        let chips = for_each(self.parts.iter().cloned(), EpisodePart::id, |part| {
            let (pick, name, spoken, is_on) = (self.pick.clone(), part.name(), part.spoken(), part.id() == now);
            chip(name, is_on, move || pick(&part)).accessibility_label(spoken)
        });
        with_arrows(scroll(Axis::Across, hstack(6.0, chips)).margins(Insets::new(0.0, margin, 0.0, margin)).no_bar().spills().scroller(&row), 32.0)
            .on_appear(move || row.to_element(now, Unit::CENTER, None))
    }
}

/// A season makes way for another: a later one comes in from the right, and an earlier one from the left.
fn season_change(goes_on: bool, is_still: bool) -> Transition {
    let comes = if is_still { Transition::Opacity.timed(Animation::ease_out(0.18)) }
        else { Transition::Offset(if goes_on { 28.0 } else { -28.0 }, 0.0).and(Transition::Opacity).timed(Animation::ease_out(0.24)) };
    Transition::apart(comes, Transition::Opacity.timed(Animation::ease_out(0.1)))
}

/// The name of a season, which opens a menu with the others.
pub struct SeasonMenu {
    pub season: Season,
    pub seasons: Rc<Vec<Season>>,
    pub size: f64,
    pub pick: Rc<dyn Fn(Option<i64>)>,
    /// Marks all of a season as watched, or takes that back. With it, the menu also says how far one is in each.
    pub mark: Option<Rc<dyn Fn(&Season)>>,
}

impl View for SeasonMenu {
    fn body(&self, cx: &mut Cx) -> El {
        let (theme, name, size, number) = (cx.theme(), self.season.name(), self.size, self.season.number);
        let (has_others, can_mark) = (self.seasons.len() > 1, self.mark.is_some() && Listing::season_line(&self.season).is_some());
        if !has_others && !can_mark { return text(name).lettering(size, Bold).min_height(44.0).says(Says { role: Some(Role::Heading), ..Says::default() }) }
        let (season, seasons, pick, mark) = (self.season.clone(), self.seasons.clone(), self.pick.clone(), self.mark.clone());
        let items = move || {
            let mut items = vec![];
            if has_others {
                let (numbers, pick) = (seasons.iter().map(|season| season.number).collect::<Vec<_>>(), pick.clone());
                items.extend(choices(&numbers, &season.number, |number| seasons.iter().find(|one| one.number == *number).map(|one| one.menu_name(mark.is_some())).unwrap_or_default(), move |number| pick(number)));
            }
            if let Some(mark) = mark.clone() && let Some(line) = Listing::season_line(&season) {
                if has_others { items.push(MenuItem::Divider) }
                let season = season.clone();
                debug_assert!(matches!(line.act, MenuAct::Mark(_)));
                items.push(MenuItem::new(line.name, move || mark(&season)).icon(icon(icon_of(line.icon), 18.0)));
            }
            items
        };
        menu(items, move |cx, is_open| {
            // The old name goes while the new one comes.
            let words = zstack(els![text(name.as_str()).lettering(size, Bold).transition(Transition::Opacity).id(number)]).align(Align::LEADING).animation(Animation::ease_out(0.24), number);
            let face = hstack(7.0, els![words, icon(Icon::Down, 19.0)]).fg(theme.text).min_height(44.0).content_shape(Shape::RECT);
            PlainPress::PRESS.face(cx, face, is_open).says(Says {
                label: Some(name.as_str().into()), hint: Some(if has_others { tr!("Shows another season") } else { tr!("Marks the season") }.into()), role: Some(Role::Heading), is_whole: true, ..Says::default()
            })
        })
    }
}

/// A still from an episode, with how far the viewer is in it.
struct EpisodeStill { episode: Episode, title: TitleRef, open: Arc<Title>, size: Size, shape: ArtShape, margin: f64 }

impl View for EpisodeStill {
    fn body(&self, _: &mut Cx) -> El {
        let (episode, margin) = (&self.episode, self.margin);
        let Some(details) = &self.open.details else { return empty() };
        let picture = EpisodePicture {
            wanted: WantedStill::of(episode, &details.genres), title: details.pictured(&self.title), size: self.size, shape: self.shape, number: episode.episode.map(|number| number.to_string()), writes_name: true,
        };
        // It can't be watched yet.
        picture.el().opacity(if episode.upcoming { 0.55 } else { 1.0 }).overlay_at(Align::BOTTOM, zstack(els![
            TitleWords::progress(episode, details).map(|part| moving_line(format!("episode/{}/{}", self.title.id, episode.id), part, move |part| progress_line(part, margin))),
        ]))
    }
}

/// An episode below the others.
#[derive(Clone)]
pub struct EpisodeRow {
    pub episode: Episode,
    pub title: TitleRef,
    pub open: Arc<Title>,
    /// It is the one on screen.
    pub is_playing: bool,
    /// With what happens in it, as far as that is known.
    pub tells: bool,
    /// Of its picture.
    pub size: Size,
    /// Whether it is on the device, or on its way there.
    pub says_download: bool,
    /// Its season too, among episodes of others.
    pub says_number: bool,
}

impl EpisodeRow {
    /// Larger where a window is wide enough and yet has its episodes below each other.
    pub fn still_of(cx: &mut Cx) -> Size {
        let (measures, usual) = (cx.measures(), RowSizes::still(&cx.measures()));
        if cx.text_size().is_accessibility() || usual == RowSizes::SMALL { RowSizes::SMALL } else { measures.grown(usual.w, usual.h) }
    }
}

impl View for EpisodeRow {
    fn body(&self, cx: &mut Cx) -> El {
        let (theme, is_large, is_phone) = (cx.theme(), cx.text_size().is_accessibility(), cx.measures().kind() == MeasuresKind::Phone);
        let (is_narrow, has_room, ink) = (is_phone || is_large, self.size.w > RowSizes::SMALL.w, theme.ink);
        let story = if self.tells { self.episode.story() } else { None };
        let words = EpisodeText {
            episode: self.episode.clone(), open: self.open.clone(), is_playing: self.is_playing, spacing: 3.0, lines: if is_large { 5 } else { 3 }, size: if has_room { 17.0 } else { 16.0 },
            series: self.says_download.then(|| self.title.id.clone()), says_number: self.says_number,
        };
        let parts = els![
            EpisodeStill {
                episode: self.episode.clone(), title: self.title.clone(), open: self.open.clone(), size: self.size, shape: if has_room { ArtShape::Still } else { ArtShape::SmallStill },
                margin: if has_room { 10.0 } else { 7.0 },
            },
            hstack(0.0, els![
                vstack(5.0, els![
                    words,
                    story.clone().filter(|_| !is_narrow).map(|story| episode_story(story, if has_room { 3 } else { 2 }, false).max_width_at(if has_room { 520.0 } else { INF }, Align::LEADING)),
                ]).align(H::Leading).fill_width(H::Leading),
                // Without one it takes no room.
                done_check(self.episode.watched, move || icon(Icon::Check, 22.0).fg(ink).pad_leading(13.0)),
            ]),
        ];
        vstack(8.0, els![
            if is_large { vstack(10.0, parts).align(H::Leading) } else { hstack(if has_room { 18.0 } else { 13.0 }, parts) }
                .flex(Flexible { max_w: Some(INF), min_h: Some(self.size.h), align: Align::LEADING, ..flexible() }),
            // Beside the still there is no room for it.
            story.filter(|_| is_narrow).map(|story| episode_story(story, if is_large { 6 } else { 3 }, false)),
        ]).align(H::Leading)
    }
}

/// An episode beside the others.
#[derive(Clone)]
pub struct EpisodeCard {
    pub episode: Episode,
    pub title: TitleRef,
    pub open: Arc<Title>,
    pub is_playing: bool,
    /// Keeps room for what happens in it, and says it as far as that is known.
    pub tells: bool,
    /// Whether it is on the device, or on its way there.
    pub says_download: bool,
    /// Its season too, among episodes of others.
    pub says_number: bool,
}

impl EpisodeCard { pub fn still(measures: &Measures) -> Size { measures.grown(252.0, 142.0) } }

impl View for EpisodeCard {
    fn body(&self, cx: &mut Cx) -> El {
        let (size, disc) = (EpisodeCard::still(&cx.measures()), cx.theme().veil(0.7));
        let still = EpisodeStill { episode: self.episode.clone(), title: self.title.clone(), open: self.open.clone(), size, shape: ArtShape::Still, margin: 10.0 };
        let check = done_check(self.episode.watched, move || icon(Icon::Check, 17.0).fg(Tone::WHITE).min_size(28.0, 28.0).back(disc, Shape::Circle).padding(8.0));
        vstack(10.0, els![
            still.el().overlay_at(Align::TOP_TRAILING, check),
            vstack(5.0, els![
                EpisodeText {
                    episode: self.episode.clone(), open: self.open.clone(), is_playing: self.is_playing, spacing: 2.0, lines: 2, size: 16.0, series: self.says_download.then(|| self.title.id.clone()),
                    says_number: self.says_number,
                },
                self.tells.then(|| episode_story(self.episode.story().unwrap_or_default(), 3, true)),
            ]).align(H::Leading)
                // The next one's words begin right after the picture.
                .pad_trailing(14.0).width_at(size.w, H::Leading),
        ]).align(H::Leading)
    }
}

struct EpisodeText {
    episode: Episode, open: Arc<Title>, is_playing: bool, spacing: f64, lines: usize, size: f64,
    /// Its id, for how the episode's download stands. `None` where that isn't said.
    series: Option<String>,
    says_number: bool,
}

impl View for EpisodeText {
    fn body(&self, cx: &mut Cx) -> El {
        let theme = cx.theme();
        let (episode, open, is_playing, says_number, series) = (self.episode.clone(), self.open.clone(), self.is_playing, self.says_number, self.series.clone());
        // Only this follows the store, which changes several times a second while something loads.
        let line = part(move |cx| {
            let download = series.as_ref().and_then(|series| Downloads::shared().find(series, Some(&episode.id)));
            let facts = TextFacts { download: download.as_ref().map(standing), is_playing, says_number };
            let Some(details) = &open.details else { return empty() };
            let (theme, now) = (cx.theme(), Date::now());
            let (notes, sign) = (facts.notes(&episode, details, now, false), facts.icon(&episode));
            if notes.is_empty() && sign.is_none() { return empty() }
            hstack(5.0, els![
                sign.map(|sign| icon(icon_of(sign), 14.0).fg(if download.is_none() { theme.muted } else { theme.ink })),
                (!notes.is_empty()).then(|| text(notes).lettering(14.0, Regular).fg(theme.muted)),
            ]).says(Says { label: Some(facts.notes(&episode, details, now, true).into()), is_whole: true, ..Says::default() })
        });
        vstack(self.spacing, els![text(TitleWords::name(&self.episode)).lettering(self.size, SemiBold).fg(theme.text).line_limit(self.lines), line]).align(H::Leading).text_align(H::Leading)
    }
}

/// What happens in an episode, in a few lines.
#[track_caller]
fn episode_story(words: String, lines: usize, keeps_room: bool) -> El {
    part(move |cx| {
        let words = text(words.as_str()).lettering(14.0, Regular).fg(cx.theme().muted);
        if keeps_room { words.line_room(lines) } else { words.line_limit(lines) }.text_align(H::Leading).fill_width(H::Leading)
    })
}

/// In the place of the episodes until they are here.
pub struct EpisodeBlanks {
    pub is_wide: bool,
    /// Set when it takes long.
    pub ask_again: Option<Act>,
}

impl View for EpisodeBlanks {
    fn body(&self, cx: &mut Cx) -> El {
        let (theme, measures, still) = (cx.theme(), cx.measures(), EpisodeRow::still_of(cx));
        let wide = EpisodeCard::still(&measures);
        let words = || vstack(8.0, els![title_blank(Some(150.0), 15.0), title_blank(Some(70.0), 13.0)]).align(H::Leading);
        let is_small = still == RowSizes::SMALL;
        let head = match self.ask_again.clone() { Some(ask) => slow_line(44.0, ask), None => title_blank(Some(120.0), 24.0).pad_y(10.0) };
        let content = if self.is_wide {
            // As many as there will be. The last one goes on to the window's edge, as in the row that comes.
            let count = ((measures.column() / (wide.w + theme.gap)).ceil() as usize).max(1);
            hstack(theme.gap, (0..count).map(|place| {
                Shape::rounded(theme.still_corner).fill(theme.surface).frame(wide.w, wide.h).accessibility_hidden(true)
                    // Room for a name, a note and a story.
                    .pad_bottom(126.0 * measures.letters()).overlay_at(Align::TOP_LEADING, words().pad_top(wide.h + 14.0)).breathes(place).id(place)
            }).collect()).width_at(measures.column(), Align::LEADING)
        } else {
            vstack(if is_small { 15.0 } else { 20.0 }, (0..4).map(|place| hstack(if is_small { 13.0 } else { 18.0 }, els![
                Shape::rounded(if is_small { theme.small_corner } else { theme.still_corner }).fill(theme.surface).frame(still.w, still.h).accessibility_hidden(true), words(), spacer(0.0),
            ]).breathes(place).id(place)).collect()).align(H::Leading)
        };
        vstack(if self.is_wide { 16.0 } else { 15.0 }, els![head, content]).align(H::Leading).pad_x(measures.margin())
    }
}
