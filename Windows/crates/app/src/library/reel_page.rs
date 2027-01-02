//! Picks something for the evening out of what the viewer kept: posters run past and come to rest on one of them.

use std::cell::Cell;

use pplay_logic::home::Dice;
use pplay_logic::library::{PosterGrid, Reel};
use pplay_pictures::{PictureFinder, PictureKind, TitlePictures, WantedPicture};
use rustc_hash::FxHashSet;

use crate::prelude::*;

/// It lies over the library. Nothing is turned round and nothing is blurred for it, the column of posters only moves.
pub struct ReelPage { pub reel: Rc<Reel>, pub close: Act }

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Step { Waiting, Running, Done }

/// What runs, and where it is.
#[derive(Clone)]
struct Run {
    reel: Rc<Reel>,
    close: Act,
    step: State<Step>,
    winner: State<Option<KeptTitle>>,
    column: State<Rc<[KeptTitle]>>,
    offset: State<f64>,
    runs: State<usize>,
    /// The last run that began. The page appears again when one comes back from a title, and then stays as it was.
    begun: Rc<Cell<Option<usize>>>,
    place: CardPlace,
}

impl PartialEq for ReelPage { fn eq(&self, other: &Self) -> bool { Rc::ptr_eq(&self.reel, &other.reel) } }

/// What the pictures are asked for with.
#[derive(Clone)]
struct Sizes { poster: Size, small: Size, scale: f64, theme: Rc<Theme> }

impl Sizes {
    fn address(title: &KeptTitle) -> Option<Url> { TitlePictures::shared().search(&WantedPicture::new(&TitleRef::from(title), PictureKind::Poster)).address }
    fn cut(&self, size: Size) -> Cut { Cut::artwork(size, ArtShape::Poster, self.scale, point(0.5, 0.5), &self.theme) }
    fn is_ready(&self, title: &KeptTitle, size: Size) -> bool { Pictures::shared().ready(Sizes::address(title).as_ref(), &self.cut(size)).is_some() }

    /// The poster that the library shows below this page stands in until the large one is there.
    fn picture(&self, title: &KeptTitle) -> TitlePicture {
        let (shown, small) = (TitleRef::from(title), self.small);
        let before = self.is_ready(title, small).then(|| PageOrigin {
            area: rect(0.0, 0.0, small.w, small.h), art: TitlePicture::new(shown.clone(), small).el(), corner: self.theme.poster_corner, poster: shown.poster.clone(), title: None, is_still: false, tint: None,
        });
        TitlePicture::new(shown, self.poster).before(before)
    }
}

impl Run {
    async fn begin(self, sizes: Sizes, is_still: bool) {
        let runs = self.runs.peek();
        if self.begun.get() == Some(runs) && self.step.peek() != Step::Waiting { return self.stop(sizes.poster.h) }
        let is_again = runs > 0;
        self.begun.set(Some(runs));
        let mut dice = Dice::by_chance();
        let Some(next) = self.reel.next_winner(&mut dice).cloned() else { return (self.close)() };
        self.step.set(Step::Waiting);
        if is_still || MainWindow::shared().system().reads_aloud { return self.show(next) }

        // Those that can be shown at once come first.
        let few: Vec<KeptTitle> = self.reel.candidates(&next, |title| sizes.is_ready(title, sizes.small), &mut dice).into_iter().cloned().collect();
        let ready = pictures(&few, &sizes, &next.id).await;
        let there: FxHashSet<&str> = ready.iter().map(String::as_str).collect();
        let (last, titles) = (if is_again { self.winner.peek() } else { None }, few.iter().collect::<Vec<_>>());
        let column: Rc<[KeptTitle]> = Reel::column(&next, &titles, &there, last.as_ref(), &mut dice).into_iter().cloned().collect();
        let count = column.len();
        if count <= 1 { return self.show(next) }
        self.winner.set(Some(next));
        self.column.set(column);
        self.offset.set(Reel::start(count, sizes.poster.h));
        // It has to be on screen in its first place before it can leave it.
        pplay_base::sleep(Duration::from_secs_f64(Reel::REST)).await;
        if self.step.peek() != Step::Waiting { return }
        self.step.set(Step::Running);
        let time = Reel::time(is_again);
        with_animation(Animation::timing(0.12, 0.8, 0.2, 1.0, time), || self.offset.set(Reel::end(count, sizes.poster.h) + Reel::PAST));
        pplay_base::sleep(Duration::from_secs_f64(time)).await;
        self.stop(sizes.poster.h)
    }

    /// Also what a click does while it runs.
    fn stop(&self, poster: f64) {
        if self.step.peek() != Step::Running { return }
        self.step.set(Step::Done);
        let end = Reel::end(self.column.peek_with(|column| column.len()), poster);
        with_animation(Animation::spring(0.3, 0.25), || self.offset.set(end))
    }

    /// Without a run.
    fn show(&self, next: KeptTitle) {
        let words = Reel::words(&next);
        self.winner.set(Some(next.clone()));
        self.column.set(Rc::new([next]));
        self.offset.set(0.0);
        with_animation(Animation::ease_out(0.2), || self.step.set(Step::Done));
        // Whoever hears the page is first told that there is another one, and would miss this.
        spawn(async move { millis(600).await; announce(&words) });
    }

    fn play(&self) { if self.step.peek() == Step::Done && let Some(winner) = self.winner.peek() { Stage::shared().play(&TitleRef::from(&winner), PlayWishes::default(), Core::shared()) } }

    fn open(&self, opens: &OpenTitle, sizes: &Sizes) {
        if self.step.peek() != Step::Done { return }
        let Some(winner) = self.winner.peek() else { return };
        let title = TitleRef::from(&winner);
        let origin = self.place.area().map(|area| PageOrigin {
            area, art: sizes.picture(&winner).el(), corner: sizes.theme.poster_corner, poster: title.poster.clone(), title: None, is_still: false, tint: PageOrigin::tint_of(title.poster.as_ref(), Look::shared()),
        });
        opens.open(title, origin)
    }
}

/// Whose pictures are ready to be shown, large or small.
async fn pictures(titles: &[KeptTitle], sizes: &Sizes, winner: &str) -> Vec<String> {
    let asking: Vec<_> = titles.iter().filter_map(Sizes::address).map(|address| { let cut = sizes.cut(sizes.poster); spawn(async move { Pictures::shared().picture(&address, cut, Haste::VeryHigh).await; }) }).collect();
    let mut turn = 0;
    loop {
        let ready: Vec<String> = titles.iter().filter(|title| sizes.is_ready(title, sizes.small) || sizes.is_ready(title, sizes.poster)).map(|title| title.id.clone()).collect();
        if Reel::has_waited(turn, &ready.iter().map(String::as_str).collect(), asking.len(), winner) { return ready }
        millis(20).await;
        turn += 1;
    }
}

impl View for ReelPage {
    fn body(&self, cx: &mut Cx) -> El {
        let (theme, measures, is_still, opens) = (cx.theme(), cx.measures(), cx.reduces_motion(), (*cx.env(&OPEN_TITLE)).clone());
        let run = Run {
            reel: self.reel.clone(), close: self.close.clone(), step: cx.state(|| Step::Waiting), winner: cx.state(|| None), column: cx.state(|| Rc::from([])), offset: cx.state(|| 0.0), runs: cx.state(|| 0),
            begun: (*cx.keep(Rc::<Cell<Option<usize>>>::default)).clone(), place: (*cx.keep(CardPlace::default)).clone(),
        };
        let sizes = Sizes { poster: Reel::poster(&measures), small: PosterGrid::of(&measures, &theme).poster, scale: cx.display_scale(), theme: theme.clone() };
        let (is_done, poster, count) = (run.step.get() == Step::Done, sizes.poster, run.runs.get());

        // One poster high. The column behind it is laid out once, and then only moves.
        let (column, offset) = (run.column.get(), run.offset.get());
        let posters = vstack(Reel::GAP, column.iter().enumerate().map(|(place, title)| sizes.picture(title).el().id(place)).collect()).fixed_size().offset(0.0, offset)
            // The last one stays until the next run begins with it.
            .opacity(if column.is_empty() { 0.0 } else { 1.0 }).id(count);
        let (clicked, opened) = (run.clone(), (opens.clone(), sizes.clone()));
        let window = color(Tone::BLACK.opacity(0.0)).frame(poster.w, poster.h).overlay_at(Align::TOP, posters).clipped().tells_place().env(&CARD_PLACE, Some(run.place.clone())).content_shape(Shape::RECT)
            .on_tap(move || if clicked.step.peek() == Step::Done { clicked.open(&opened.0, &opened.1) } else { clicked.stop(opened.1.poster.h) }).accessibility_hidden(true);

        let name = run.winner.get().map(|winner| text(Reel::words(&winner)).lettering(21.0, Bold).line_room(2).text_align(H::Center).says(Says { role: Some(Role::Heading), ..Says::default() }));
        // They go at once, or the next one's name could be read before it runs.
        let words = vstack(14.0, els![name, buttons(&run, &opens, &sizes)]).max_width_at(340.0, H::Center).opacity(if is_done { 1.0 } else { 0.0 }).allows_hit_testing(is_done).accessibility_hidden(!is_done)
            .animation(is_done.then_some(Animation::ease_out(0.2)), is_done);
        let (ground, closes, begins) = (run.clone(), run.close.clone(), run.clone());
        zstack(els![
            color(theme.background).content_shape(Shape::RECT).on_tap(move || if ground.step.peek() == Step::Done { (ground.close)() } else { ground.stop(poster.h) }).accessibility_hidden(true),
            vstack(22.0, els![window, words]).pad_x(measures.margin()),
        ]).fill_all(Align::CENTER)
            .overlay_at(Align::TOP_TRAILING, icon_button_on(tr!("Close"), Icon::Close, 24.0, Some(theme.surface), { let close = closes.clone(); move || close() }).pad_trailing(measures.margin()).pad_top(10.0))
            .background(empty().on_shortcut(Shortcut::new(Key::Escape), move || closes()))
            .background(if is_done && Core::shared().gives_sources() { let plays = run.clone(); empty().on_shortcut(Shortcut::new(Key::Enter), move || plays.play()) } else { empty() })
            .text_up_to(TextSize::XXX_LARGE)
            .task_id(count, move || begins.clone().begin(sizes.clone(), is_still))
    }
    fn same(&self, other: &Self) -> bool { self == other }
}

fn buttons(run: &Run, opens: &OpenTitle, sizes: &Sizes) -> El {
    let style = |look: ButtonLook| ThemeButton::new(look).height(50.0).fills();
    let (plays, shows, again, opens, sizes) = (run.clone(), run.clone(), run.runs, opens.clone(), sizes.clone());
    vstack(14.0, els![
        Core::shared().gives_sources().then(|| style(ButtonLook::Main).button(move || plays.play(), caption(tr!("Play"), Icon::Play, 21.0))),
        hstack(10.0, els![
            style(ButtonLook::Quiet).padding(10.0).button(move || shows.open(&opens, &sizes), text(tr!("See details"))),
            style(ButtonLook::Quiet).padding(10.0).button(move || again.update(|runs| *runs += 1), text(tr!("Pick again"))),
        ]),
    ])
}
