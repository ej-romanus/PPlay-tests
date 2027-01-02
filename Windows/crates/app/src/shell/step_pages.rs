//! The pages of each place, one on the other. On a computer they come and go without a movement, but for a title's, which grows out of its picture.

use crate::account::AccountPage;
use crate::addons::{AddonPage, AddonsPage, ShopPage};
use crate::calendar::CalendarPage;
use crate::downloads::DownloadsPage;
use crate::home::{DeckPage, HomePage};
use crate::letterboxd::{LetterboxdFilmsPage, LetterboxdPage};
use crate::library::LibraryPage;
use crate::lists::ListPage;
use crate::past::{PastPage, YearPage};
use crate::people::PersonPage;
use crate::prelude::*;
use crate::queue::QueuePage;
use crate::search::{DiscoverPage, SearchPage};
use crate::settings::*;
use crate::title::{RatingsPage, TitlePage};

/// The pages of a place from its first to the one on top. Those below keep everything as it was left, and nobody can see or reach them.
fn stack(pages: Vec<El>) -> El {
    let last = pages.len() - 1;
    zstack(pages.into_iter().enumerate().map(|(depth, page)| {
        let is_on_top = depth == last;
        page.fill_all(Align::TOP_LEADING).opacity(if is_on_top { 1.0 } else { 0.0 }).allows_hit_testing(is_on_top).accessibility_hidden(!is_on_top).disabled(!is_on_top).id(depth)
    }).collect()).fill_all(Align::TOP_LEADING).still()
}

fn act(act: impl Fn(&'static Places) + 'static) -> Act { Rc::new(move || act(Places::shared())) }

// MARK: The places with titles

#[track_caller]
pub fn title_stack(place: Place) -> El {
    part(move |cx| {
        let (places, measures, theme, scale) = (Places::shared(), cx.measures(), cx.theme(), cx.display_scale());
        let steps = places.path(place);
        let mut pages = vec![start(place)];
        pages.extend(steps.iter().map(|step| StepPage { step: step.clone(), place }.el().id(step)));
        stack(pages).env(&OPEN_TITLE, cx.keep(|| OpenTitle::new(move |title, origin| {
            let stays = origin.as_ref().is_some_and(|origin| origin.stands_in(&measures));
            if origin.is_some() {
                ask_ahead(&title, place);
                // Cut as the page will want it. Where nothing is known of it yet, the page itself has to wait for the details too.
                if let Some(address) = title.background.clone() { let cut = title_cut(&measures, &theme, scale); spawn(async move { Pictures::shared().picture(&address, cut, Haste::Normal).await; }); }
            }
            Places::shared().open_title_in(title, place, origin.map(|origin| Rc::new(origin) as Rc<dyn std::any::Any>), stays)
        })).as_ref().clone())
    })
}

/// The page only comes once the picture has grown over the whole window. Its details are on their way by then.
fn ask_ahead(title: &TitleRef, place: Place) {
    // The core has one title open, and the page that is still there may be another one's.
    if matches!(Places::shared().path(place).last(), Some(PageStep::Title(_))) { return }
    let core = Core::shared();
    if core.phase.peek() == Phase::Ready && !core.title.peek_with(|open| open.as_ref().is_some_and(|open| open.id == title.id && open.r#type == title.r#type)) { core.send(CoreCommand::OpenTitle { r#type: title.r#type.clone(), id: title.id.clone(), video: title.video.clone() }) }
}

fn start(place: Place) -> El {
    part(move |_| {
        let places = Places::shared();
        let is_on_screen = places.is_at_start(place) && !Stage::shared().covers();
        match place {
            Place::Home => {
                let only = places.only();
                when_ready(true, move || {
                    let page = HomePage { only, is_on_screen, open_addons: act(|places| places.open(SettingsStep::Addons)), open_downloads: act(|places| places.open(SettingsStep::Downloads)) };
                    // Each begins at its top.
                    zstack(els![page.el().transition(Transition::Opacity).id(only)]).animation(Motion::FADE, only)
                })
            }
            Place::Search => when_ready(false, move || SearchPage { is_on_screen }.el()),
            Place::Discover => {
                let start = places.discover_start();
                when_ready(false, move || {
                    DiscoverPage { start: start.choice.clone(), place, is_on_screen, go_back: None, open_addons: act(|places| places.open(SettingsStep::Addons)) }.el().id(start.id)
                })
            }
            Place::Calendar => when_ready(false, move || CalendarPage { is_on_screen }.el()),
            Place::Library | Place::Addons | Place::Settings => when_ready(false, || LibraryPage {}.el()),
        }
    })
}

#[derive(PartialEq)]
struct StepPage { step: PageStep, place: Place }

impl View for StepPage {
    fn body(&self, _: &mut Cx) -> El {
        let (places, place) = (Places::shared(), self.place);
        let is_on_screen = places.is_on_top(&self.step, place) && !Stage::shared().covers();
        let open_addons = act(|places| places.open(SettingsStep::Addons));
        match self.step.clone() {
            PageStep::Title(title) => {
                let origin = places.origin(place).filter(|_| is_on_screen).and_then(|origin| origin.downcast::<PageOrigin>().ok());
                TitlePage { title, is_on_screen, origin, open_addons }.el()
            }
            PageStep::Past => PastPage { is_on_screen }.el(),
            PageStep::Year(number) => YearPage { number, is_on_screen }.el(),
            PageStep::Deck => DeckPage { is_on_screen }.el(),
            PageStep::Queue => QueuePage {}.el(),
            PageStep::Person(person) => PersonPage { person, is_on_screen }.el(),
            PageStep::List(list) => ListPage { list, is_on_screen }.el(),
            // From Home it can be opened while the core still starts.
            PageStep::Discover { choice } => when_ready(false, move || {
                DiscoverPage { start: choice.clone(), place, is_on_screen, go_back: Some(act(|places| places.go_back())), open_addons: open_addons.clone() }.el()
            }),
        }
    }
    fn same(&self, other: &Self) -> bool { self == other }
}

// MARK: Add-ons and Settings

#[track_caller]
pub fn settings_stack(place: Place) -> El {
    part(move |_| {
        let places = Places::shared();
        let steps = if place == Place::Addons { places.addons.get() } else { places.settings.get() };
        let mut pages = vec![when_ready(false, move || if place == Place::Addons { AddonsPage { go_back: None }.el() } else { SettingsPage {}.el() })];
        pages.extend(steps.into_iter().map(|step| SettingsStepPage { step: step.clone() }.el().id(step)));
        stack(pages)
    })
}

/// The page that a line leads to.
#[derive(PartialEq)]
struct SettingsStepPage { step: SettingsStep }

impl View for SettingsStepPage {
    fn body(&self, _: &mut Cx) -> El {
        let go_back = Some(act(|places| places.go_back()));
        match self.step.clone() {
            SettingsStep::Account => AccountPage { go_back }.el(),
            SettingsStep::Letterboxd => LetterboxdPage { go_back }.el(),
            SettingsStep::LetterboxdFilms => LetterboxdFilmsPage { go_back }.el(),
            SettingsStep::Addons => AddonsPage { go_back }.el(),
            SettingsStep::Shop => ShopPage { go_back }.el(),
            SettingsStep::Addon(address) => AddonPage { address, go_back }.el(),
            SettingsStep::Appearance => AppearancePage { go_back }.el(),
            SettingsStep::Playback => PlaybackPage { go_back }.el(),
            SettingsStep::Buttons => ButtonsPage { go_back }.el(),
            SettingsStep::Languages => LanguagesPage { go_back }.el(),
            SettingsStep::Picture => PicturePage { go_back }.el(),
            SettingsStep::Shaders => ShadersPage { go_back }.el(),
            SettingsStep::HdrFrames => HdrFramesPage { go_back }.el(),
            SettingsStep::Sound => SoundPage { go_back }.el(),
            SettingsStep::Subtitles => SubtitlesPage { is_anime: false, go_back }.el(),
            SettingsStep::AnimeSubtitles => SubtitlesPage { is_anime: true, go_back }.el(),
            SettingsStep::Letters => LettersPage { is_anime: false, go_back }.el(),
            SettingsStep::AnimeLetters => LettersPage { is_anime: true, go_back }.el(),
            SettingsStep::Downloads => DownloadsPage { go_back }.el(),
            SettingsStep::HomeRows => HomeRowsPage { go_back }.el(),
            SettingsStep::Widgets => WidgetsPage { go_back }.el(),
            SettingsStep::Notices => NoticesPage { go_back }.el(),
            SettingsStep::Ratings => RatingsPage { go_back }.el(),
            SettingsStep::Link => OpenLinkPage { go_back }.el(),
            SettingsStep::Share => SharePage { go_back }.el(),
            SettingsStep::Copy => CopyPage { go_back }.el(),
            SettingsStep::Tips => TipsPage { go_back }.el(),
            SettingsStep::Version => VersionPage { go_back }.el(),
            SettingsStep::Acknowledgements => AcknowledgementsPage { go_back }.el(),
            SettingsStep::Licence(licence) => LicencePage { licence, go_back }.el(),
        }
    }
    fn same(&self, other: &Self) -> bool { self == other }
}

// MARK: Every page

/// What was saved has to be opened first. That takes a moment, in which a page stays empty.
/// - `shows_early`: the page has something to show before that.
#[track_caller]
fn when_ready(shows_early: bool, content: impl Fn() -> El + 'static) -> El {
    part(move |cx| {
        let theme = cx.theme();
        match Core::shared().phase.get() {
            Phase::Failed(problem) => {
                let again = ThemeButton::new(ButtonLook::Main).height(50.0).fills().button(|| Core::shared().start(), text(tr!("Try again")));
                let what = text(problem).lettering(13.0, Regular).fg(theme.muted);
                vstack(8.0, els![notice(Icon::Info, tr!("PPlay couldn’t open what it saved"), tr!("Try again, or restart the device."), els![again, what])])
                    .padding(24.0).fill_all(Align::CENTER).background(color(theme.background))
            }
            phase if shows_early || phase == Phase::Ready => content(),
            _ => color(theme.background),
        }
    })
}
