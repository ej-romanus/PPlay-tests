//! The large cards at the top of Home that one turns to.

use crate::home::HomeHero;
use crate::prelude::*;
use pplay_base::clock;
use pplay_logic::home::{HomeFeatured, HomeTurn};
use rustc_hash::{FxHashMap, FxHashSet};
use std::cell::{Cell, RefCell};
use std::sync::Arc;
use std::time::Instant;

/// The large card at the top of Home, and a few more beside it to turn to. It never turns by itself.
///
/// Home opens with the first one alone, exactly as if there were no others. They come once the app has time.
pub struct HomeTurns {
    pub featured: HomeFeatured,
    pub others: Arc<Vec<HomeFeatured>>,
    pub can_play: bool,
    /// The ids of what plays without a connection. `None` while there is one.
    pub on_device: Option<Rc<FxHashSet<String>>>,
    pub height: f64,
    pub is_on_screen: bool,
    pub open_downloads: Act,
    /// How much room the words of the highest one take.
    pub words: State<f64>,
    /// The one it came to rest at, for the page's colour. `None` for the first.
    pub turned: State<Option<TitleRef>>,
}

thread_local! {
    /// The app has started, and what comes later doesn't have to wait for that.
    static HAS_SETTLED: Cell<bool> = const { Cell::new(false) };
}

/// What there is to know the colours of.
#[derive(Clone, PartialEq)]
struct Coloured { first: String, made: usize, count: usize }

/// Each card has its own, or it would come in with the shade of the one before and change after it has come to rest.
fn tint(title: &TitleRef, tints: &FxHashMap<String, Tone>) -> Option<Tone> { tints.get(&title.id).copied().or_else(|| Pictures::shared().known_tint(title.poster.as_ref())) }

impl HomeTurns {
    fn settle(&self, turn: &HomeTurn) -> impl Fn() + 'static + use<> {
        let (place, others, turned) = (turn.place(), self.others.clone(), self.turned);
        move || {
            let now = place.checked_sub(1).and_then(|place| others.get(place)).map(|other| other.title.clone());
            if now != turned.peek() { with_animation(Animation::ease_out(0.3), || turned.set(now)) }
        }
    }
}

impl View for HomeTurns {
    fn body(&self, cx: &mut Cx) -> El {
        let (measures, is_still) = (cx.measures(), cx.reduces_motion());
        let (is_ready, current) = (cx.state(|| false), cx.state(|| None::<String>));
        // So many were in sight or are the next ones. The rest is only made when someone gets near it.
        let made = cx.state(|| 2usize);
        let heights = cx.keep(|| RefCell::new(FxHashMap::<String, f64>::default()));
        // The colours of their titles, by the titles' ids.
        let tints = cx.state(FxHashMap::<String, Tone>::default);
        let (left, scroller) = (cx.keep(|| Cell::new(None::<Instant>)), cx.keep(Scroller::default));
        // Where an arrow sends the row, and how far that still was. Until it is there, the row's place says nothing.
        let going = cx.keep(|| Cell::new(None::<(f64, f64)>));

        let turn = HomeTurn::new(self.others.iter().map(|other| other.title.id.as_str()), current.get());
        let (turns, place, page, height) = (is_ready.get() && !self.others.is_empty(), turn.place(), measures.page(), self.height);

        // The first card is the same view before and after the others come, so a press on it in that moment isn't lost.
        let all: Vec<(String, HomeFeatured)> = std::iter::once((HomeTurn::FIRST.to_owned(), self.featured.clone()))
            .chain(self.others.iter().filter(|_| turns).map(|other| (other.title.id.clone(), other.clone()))).collect();
        let (count, near) = (all.len(), made.get());
        let titles: Vec<TitleRef> = all.iter().take(near).map(|(_, card)| card.title.clone()).collect();
        let known = tints.get();
        let cards = for_each(all.into_iter().enumerate(), |(_, (id, _))| id.clone(), |(index, (id, featured))| {
            if index >= near { return empty().frame(page, height) }
            let (tone, heights, words) = (tint(&featured.title, &known), heights.clone(), self.words);
            let tells = move |tall: f64| {
                heights.borrow_mut().insert(id.clone(), tall);
                // Never lower while one turns, or the rows below would move.
                words.set(heights.borrow().values().copied().fold(0.0, f64::max))
            };
            let is_here = self.on_device.as_ref().is_none_or(|ids| ids.contains(&featured.title.id));
            HomeHero { featured, can_play: self.can_play, is_here, height, open_downloads: self.open_downloads.clone(), turns, words: Rc::new(tells) }.el()
                .themed(tone).frame(page, height).accessibility_hidden(index != place)
        });

        let (names, now_going) = (turn.names.clone(), going.clone());
        let row = scroll(Axis::Across, hstack(0.0, cards)).disabled(!turns).rests(Rest::OnPage).no_bar().scroller(&scroller).on_scroll(move |at| {
            if at.seen < 1.0 { return }
            if let Some((target, away)) = now_going.get() {
                let now = (at.offset - target).abs();
                // A hand can take the row on its way, and then it goes where that wants it.
                if now < 1.0 || now > away + 1.0 { now_going.set(None) } else { return now_going.set(Some((target, now))) }
            }
            let place = (at.offset / at.seen).round().max(0.0) as usize;
            if let Some(name) = names.get(place) && (place > 0 || current.peek().is_some()) { current.set(Some(name.clone())) }
        }).el().frame(page, height);
        // A card's colour comes with its poster, which isn't what it shows.
        let row = row.task_id(Coloured { first: self.featured.title.id.clone(), made: near, count }, move || {
            let titles = titles.clone();
            async move {
                for title in titles {
                    let Some(poster) = &title.poster else { continue };
                    let (known, found) = (tints.peek_with(|tints| tint(&title, tints)), Pictures::shared().tint(poster).await);
                    if found != known { tints.update(|tints| match found { Some(found) => { tints.insert(title.id, found); } None => { tints.remove(&title.id); } }) }
                }
            }
        });

        let go: Rc<dyn Fn(isize)> = {
            let (turn, scroller, going) = (turn.clone(), scroller.clone(), going.clone());
            Rc::new(move |steps| {
                let next = turn.next(steps).to_owned();
                let target = HomeTurn { current: Some(next.clone()), ..turn.clone() }.place() as f64 * page;
                going.set((!is_still).then(|| (target, (scroller.offset() - target).abs())));
                let motion = (!is_still).then_some(Animation::ease_in_out(0.35));
                scroller.to(target, motion);
                with_animation(motion, || current.set(Some(next)))
            })
        };
        let (rest, settle, dots) = (self.settle(&turn), self.settle(&turn), turn.clone());
        let (rest, stands) = (Rc::new(rest), scroller.clone());
        let (names, back) = (turn.names.clone(), scroller.clone());
        row.steps_back()
            .overlay_at(Align::BOTTOM, if turns { TurnDots { turn: dots, go }.el().offset(0.0, TurnDots::HEIGHT) } else { empty() })
            .task(move || async move {
                // Everything that belongs to opening the app comes first.
                if !HAS_SETTLED.get() { pplay_base::sleep(HomeTurn::SETTLES).await }
                Openings::quiet().await;
                HAS_SETTLED.set(true);
                is_ready.set(true);
            })
            .task_id(place, move || {
                let rest = rest.clone();
                async move {
                    made.update(|made| *made = (*made).max(place + 2));
                    // The place changes halfway, and the page's colour once the card is about there. A finger that turns on doesn't stop here, and so the
                    // page takes only the colour of the last one.
                    pplay_base::sleep(HomeTurn::RESTS).await;
                    rest();
                }
            })
            .on_change((turn.names.clone(), page), move |_, _| {
                // The one that is shown can go, such as when it was begun.
                if current.peek().is_some_and(|current| !names.contains(&current)) { current.set(Some(HomeTurn::FIRST.into())) }
                heights.borrow_mut().retain(|name, _| names.contains(name));
                // The card that one looks at stays in sight, wherever it is in the row now.
                let place = HomeTurn { names: names.clone(), current: current.peek() }.place();
                going.set(None);
                stands.to(place as f64 * page, None);
                settle()
            })
            .on_change(MainWindow::shared().is_seen(), move |_, is_seen| {
                if !is_seen { return left.set(Some(clock::now())) }
                if left.take().is_some_and(|left| clock::now() - left > HomeTurn::LONG) { current.set(Some(HomeTurn::FIRST.into())); back.to_start(None) }
            })
    }
}

/// Below the card, in the room that is there anyway: how many there are, and which one this is.
struct TurnDots { turn: HomeTurn, go: Rc<dyn Fn(isize)> }

impl TurnDots {
    const HEIGHT: f64 = 22.0;

    /// Many mice can't scroll sideways.
    fn arrow(&self, show: Icon, way: isize, is_wanted: bool, theme: &Theme) -> El {
        let go = self.go.clone();
        icon(show, 16.0).fg(theme.muted).frame(30.0, TurnDots::HEIGHT).content_shape(Shape::RECT).press_button(move || go(way)).opacity(if is_wanted { 1.0 } else { 0.3 })
    }
}

impl View for TurnDots {
    fn body(&self, cx: &mut Cx) -> El {
        let (theme, is_still, place, count) = (cx.theme(), cx.reduces_motion(), self.turn.place(), self.turn.names.len());
        let dots = for_each(0..count, |index| *index, |index| {
            let is_it = index == place;
            Shape::Capsule.fill(theme.text.opacity(if is_it { 0.9 } else { 0.3 })).frame(if is_it { 16.0 } else { 6.0 }, 6.0)
        });
        let go = self.go.clone();
        hstack(6.0, els![self.arrow(Icon::Back, -1, place > 0, &theme), dots, self.arrow(Icon::Right, 1, place + 1 < count, &theme)])
            .animation((!is_still).then_some(Animation::ease_out(0.2)), place).height(TurnDots::HEIGHT).transition(Transition::Opacity)
            .says(Says {
                label: Some(tr!("Titles at the top").into()), value: Some(self.turn.spoken().into()), is_whole: true,
                adjusts: Some(Rc::new(move |is_more| go(if is_more { 1 } else { -1 }))), ..Says::default()
            })
    }
}
