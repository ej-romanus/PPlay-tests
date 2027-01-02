use crate::shell::*;
use crate::core::Gift;
use crate::home::HomeKind;
use crate::lists::TitleList;
use std::cell::RefCell;
use std::rc::Rc;

const ADDRESS: &str = "https://films.example/manifest.json";

fn places() -> &'static Places { Box::leak(Box::new(Places::new())) }
fn film() -> TitleRef { TitleRef::new("movie", "tt1", "One") }
fn other() -> TitleRef { TitleRef::new("movie", "tt2", "Two") }
fn page(title: TitleRef) -> PageStep { PageStep::Title(title) }
fn discover(choice: &str) -> PageStep { PageStep::Discover { choice: Some(choice.into()) } }
fn add(places: &Places, step: PageStep, place: Place) { places.set_path(place, [places.path(place).to_vec(), vec![step]].concat()) }

#[test]
fn a_second_tap_goes_back_to_the_start() {
    let places = places();
    places.set_path(Place::Home, vec![page(film()), page(other())]);
    places.choose(Place::Library);
    assert_eq!(*places.path(Place::Home), [page(film()), page(other())]);
    places.choose(Place::Home);
    assert!(places.is_on_top(&page(other()), Place::Home));
    places.choose(Place::Home);
    assert!(places.is_at_start(Place::Home));
}

#[test]
fn the_stack_lies_on_whatever_is_there() {
    let places = places();
    places.choose(Place::Library);
    places.open_deck();
    places.open_deck();
    assert!(*places.path(Place::Library) == [PageStep::Deck] && places.is_on_top(&PageStep::Deck, Place::Library) && places.has_tint());
    places.leave_deck();
    assert!(places.current() == Place::Home && places.path(Place::Library).is_empty());
    // Settings has no titles to put it on.
    places.show(Place::Settings);
    places.open_deck();
    assert!(places.current() == Place::Home && *places.path(Place::Home) == [PageStep::Deck]);
    places.leave_deck();
    assert!(places.is_at_start(Place::Home));
}

#[test]
fn one_more_tap_goes_to_the_top() {
    let places = places();
    places.set_path(Place::Home, vec![page(film())]);
    places.choose(Place::Home);
    assert_eq!(places.top_calls(Place::Home), 0); // that took the film's page away
    places.choose(Place::Home);
    assert_eq!(places.top_calls(Place::Home), 1);
    places.choose(Place::Library);
    assert_eq!((places.top_calls(Place::Home), places.top_calls(Place::Library)), (1, 0));
}

/// Keeps what would be drawn until it is over.
#[derive(Default)]
struct Motion { waiting: RefCell<Vec<Box<dyn FnOnce()>>> }

impl Motion { fn finish(&self) { for one in self.waiting.take() { one() } } }

impl PageMotion for Motion {
    fn open(&self, _: PageOrigin, _: bool, show: Box<dyn FnOnce()>) { self.waiting.borrow_mut().push(show) }
    fn close(&self, _: PageOrigin, _: Option<PulledPage>, leave: Box<dyn FnOnce()>) { self.waiting.borrow_mut().push(leave) }
    fn close_glance(&self) {}
}

fn corner(places: &Places) -> Option<i32> { places.origin(Place::Home).and_then(|origin| origin.downcast_ref::<i32>().copied()) }

#[test]
fn a_page_knows_what_it_grew_out_of() {
    let (places, motion) = (places(), Rc::new(Motion::default()));
    places.set_motion(Some(motion.clone()));
    places.open_title_in(film(), Place::Home, Some(Rc::new(10)), false);
    // The page comes once the picture has grown.
    assert!(places.path(Place::Home).is_empty());
    motion.finish();
    assert_eq!(*places.path(Place::Home), [page(film())]);
    assert_eq!(corner(places), Some(10));
    // The next one was opened from a menu.
    places.open_title_in(other(), Place::Home, None, false);
    assert_eq!(corner(places), None);
    places.go_back();
    assert_eq!(corner(places), Some(10));
    // It went with a swipe, and comes again from elsewhere.
    places.set_path(Place::Home, Vec::new());
    places.set_path(Place::Home, vec![page(film())]);
    assert_eq!(corner(places), None);
}

#[test]
fn without_motion_a_page_is_there_at_once() {
    let places = places();
    places.open_title_in(film(), Place::Home, Some(Rc::new(10)), false);
    assert!(*places.path(Place::Home) == [page(film())] && corner(places) == Some(10));
    places.go_back();
    assert!(places.is_at_start(Place::Home));
}

/// Whoever goes back and taps the next card at once gets its page, and only once.
#[test]
fn a_card_can_be_tapped_while_a_page_still_closes() {
    let (places, motion) = (places(), Rc::new(Motion::default()));
    places.set_motion(Some(motion.clone()));
    places.open_title_in(film(), Place::Home, Some(Rc::new(10)), false);
    motion.finish();
    places.go_back();
    places.go_back();
    motion.finish();
    assert!(places.is_at_start(Place::Home));
    places.open_title_in(other(), Place::Home, Some(Rc::new(200)), false);
    places.open_title_in(other(), Place::Home, Some(Rc::new(200)), false);
    motion.finish();
    assert!(*places.path(Place::Home) == [page(other())] && corner(places) == Some(200));
}

#[test]
fn the_queue_opens_once_above_the_library() {
    let places = places();
    places.open_queue();
    places.open_queue();
    assert!(*places.path(Place::Library) == [PageStep::Queue] && places.is_on_top(&PageStep::Queue, Place::Library));
    places.go_back();
    assert!(places.is_at_start(Place::Library));
}

#[test]
fn a_page_of_settings_opens_in_settings() {
    let places = places();
    places.open(SettingsStep::Appearance);
    assert!(places.current() == Place::Settings && places.settings.get() == [SettingsStep::Appearance]);
}

#[test]
fn only_what_is_in_front_is_on_screen() {
    let places = places();
    places.set_path(Place::Home, vec![page(film())]);
    assert!(places.is_on_top(&page(film()), Place::Home) && !places.is_at_start(Place::Home));
    places.set_path(Place::Library, vec![page(other())]);
    assert!(!places.is_on_top(&page(other()), Place::Library));
    places.show(Place::Library);
    assert!(places.is_on_top(&page(other()), Place::Library) && !places.is_on_top(&page(film()), Place::Home) && places.has_tint());
    places.go_back();
    assert!(places.is_at_start(Place::Library) && !places.has_tint());
    places.go_back();
    assert_eq!(*places.path(Place::Home), [page(film())]);
}

#[test]
fn the_addons_stay_on_screen_when_the_bar_changes() {
    let (places, addon) = (places(), SettingsStep::Addon(ADDRESS.into()));
    places.open(SettingsStep::Addons);
    assert!(places.current() == Place::Settings && places.settings.get() == [SettingsStep::Addons]);
    places.settings.update(|steps| steps.push(addon.clone()));
    places.lay_out(true);
    assert!(places.current() == Place::Addons && places.addons.get() == [addon.clone()] && places.settings.get().is_empty());
    places.lay_out(false);
    assert!(places.current() == Place::Settings && places.settings.get() == [SettingsStep::Addons, addon]);
    places.lay_out(true);
    places.open(SettingsStep::Addons);
    assert!(places.is_at_start(Place::Addons));
}

#[test]
fn a_hidden_place_does_not_come_forward() {
    let places = places();
    places.open(SettingsStep::Addons);
    places.show(Place::Home);
    places.lay_out(true);
    assert!(places.current() == Place::Home && places.settings.get().is_empty());
}

#[test]
fn the_bars_have_their_places() {
    assert_eq!(Place::IN_BOTTOM_BAR, [Place::Home, Place::Search, Place::Calendar, Place::Library]);
    assert_eq!(
        TopChoice::ALL,
        [
            TopChoice::Place(Place::Search),
            TopChoice::Place(Place::Home),
            TopChoice::Only(HomeKind::Series),
            TopChoice::Only(HomeKind::Films),
            TopChoice::Place(Place::Discover),
            TopChoice::Place(Place::Library),
            TopChoice::Place(Place::Calendar)
        ]
    );
}

#[test]
fn series_alone_are_part_of_home() {
    let (places, series) = (places(), TopChoice::Only(HomeKind::Series));
    assert_eq!(places.top_choice(), TopChoice::Place(Place::Home));
    places.set_path(Place::Home, vec![page(film())]);
    places.choose_top(series);
    assert!(places.current() == Place::Home && places.only() == Some(HomeKind::Series) && places.is_at_start(Place::Home) && places.top_choice() == series);
    // A second tap goes back to its first page, as at every place.
    places.set_path(Place::Home, vec![page(film())]);
    places.choose_top(series);
    assert!(places.only() == Some(HomeKind::Series) && places.is_at_start(Place::Home));
    places.choose_top(TopChoice::Place(Place::Library));
    assert_eq!(places.top_choice(), TopChoice::Place(Place::Library));
    // At the bottom, Home is as it was left. At the top it means everything.
    places.choose(Place::Home);
    assert_eq!(places.only(), Some(HomeKind::Series));
    places.choose_top(TopChoice::Place(Place::Home));
    assert!(places.only().is_none() && places.current() == Place::Home);
}

#[test]
fn discover_stays_on_screen_when_the_bar_changes() {
    let places = places();
    places.open_discover(Some("popular".into()));
    assert!(places.current() == Place::Search && places.is_on_top(&discover("popular"), Place::Search));
    add(places, page(film()), Place::Search);
    places.chosen.borrow_mut().insert(Place::Search, discover("horror"));
    places.lay_out(true);
    assert_eq!((places.current(), places.discover_start().choice.as_deref()), (Place::Discover, Some("horror")));
    assert!(*places.path(Place::Discover) == [page(film())] && places.path(Place::Search).is_empty());
    let start = places.discover_start();
    places.chosen.borrow_mut().insert(Place::Discover, discover("drama"));
    places.go_back();
    assert!(places.is_at_start(Place::Discover));
    places.lay_out(false);
    assert!(places.current() == Place::Search && *places.path(Place::Search) == [discover("drama")]);
    // The page is made anew, also for the same choice.
    places.lay_out(true);
    assert!(places.discover_start().choice.as_deref() == Some("drama") && places.discover_start() != start);
}

#[test]
fn a_rows_list_stays_in_its_place() {
    let (places, list) = (places(), discover("popular"));
    places.set_path(Place::Home, vec![list.clone()]);
    places.lay_out(true);
    assert!(places.current() == Place::Home && places.is_on_top(&list, Place::Home) && places.holds_discover(Place::Home) && !places.has_tint());
    add(places, page(film()), Place::Home);
    assert!(places.has_tint() && places.holds_discover(Place::Home));
    places.go_back();
    places.go_back();
    assert!(places.is_at_start(Place::Home) && !places.holds_discover(Place::Home) && places.has_tint());
}

/// The page of the title that has nothing to play waits.
#[test]
fn the_way_to_a_first_addon_leads_back_to_the_title() {
    for has_top_bar in [false, true] {
        let places = places();
        places.lay_out(has_top_bar);
        places.set_path(Place::Home, vec![page(film())]);
        places.find_addons();
        assert!(places.shop_gift.get() == Some(Gift::Sources) && places.waiting_title() == Some(film()));
        if has_top_bar {
            assert!(places.current() == Place::Addons && places.addons.get() == [SettingsStep::Shop]);
        } else {
            assert!(places.current() == Place::Settings && places.settings.get() == [SettingsStep::Addons, SettingsStep::Shop]);
        }
        places.leave_addons();
        assert!(
            places.current() == Place::Home
                && *places.path(Place::Home) == [page(film())]
                && places.addons.get().is_empty()
                && places.settings.get().is_empty()
        );
        // Without a title Home is where one finds something.
        places.show(Place::Library);
        places.find_addons();
        assert!(places.waiting_title().is_none());
        places.leave_addons();
        assert!(places.current() == Place::Home && places.is_at_start(Place::Home));
    }
}

#[test]
fn the_way_back_from_the_addons_leads_to_where_it_began() {
    let places = places();
    places.set_path(Place::Home, vec![page(film())]);
    places.open(SettingsStep::Addons);
    places.go_back();
    assert!(places.current() == Place::Home && *places.path(Place::Home) == [page(film())]);
    places.find_addons();
    places.go_back();
    assert_eq!(places.settings.get(), [SettingsStep::Addons]);
    places.go_back();
    assert!(places.current() == Place::Home && *places.path(Place::Home) == [page(film())]);
}

#[test]
fn the_page_of_an_addon_goes_along_to_its_new_address() {
    let (places, new) = (places(), "https://films.example/new/manifest.json");
    places.open(SettingsStep::Addons);
    places.settings.update(|steps| steps.push(SettingsStep::Addon(ADDRESS.into())));
    places.setting_up.set(Some(ADDRESS.into()));
    places.addon_moved(ADDRESS, new);
    assert!(places.settings.get() == [SettingsStep::Addons, SettingsStep::Addon(new.into())] && places.setting_up.get().is_none());
}

#[test]
fn the_way_back_from_the_downloads_leads_to_where_it_began() {
    let places = places();
    places.open(SettingsStep::Downloads);
    places.go_back();
    assert!(places.current() == Place::Home && places.settings.get().is_empty());
}

#[test]
fn settings_leads_back_to_where_it_was_opened() {
    let places = places();
    places.show(Place::Library);
    places.choose(Place::Settings);
    assert!(places.is_at_start(Place::Settings));
    places.settings.update(|steps| steps.push(SettingsStep::Appearance));
    places.go_back();
    assert!(places.current() == Place::Settings && places.settings.get().is_empty());
    places.go_back();
    assert_eq!(places.current(), Place::Library);
}

#[test]
fn settings_never_leads_back_to_a_place_that_is_gone() {
    let places = places();
    places.lay_out(true);
    places.show(Place::Discover);
    places.choose(Place::Settings);
    places.lay_out(false);
    places.go_back();
    assert_eq!(places.current(), Place::Home);
}

#[test]
fn the_way_back_from_letterboxd_leads_to_where_it_began() {
    let places = places();
    places.show(Place::Calendar);
    places.open(SettingsStep::Letterboxd);
    places.go_back();
    assert!(places.current() == Place::Calendar && places.settings.get().is_empty());
}

#[test]
fn a_list_lies_where_it_was_found_also_after_the_way_to_a_key() {
    let (places, list) = (places(), PageStep::List(TitleList { path: "lists/1".into(), name: "Heists".into(), ..TitleList::default() }));
    places.show(Place::Search);
    places.push(list.clone());
    assert!(places.is_on_top(&list, Place::Search) && places.has_tint());
    places.open(SettingsStep::Ratings);
    places.go_back();
    assert!(places.is_on_top(&list, Place::Search) && places.settings.get().is_empty());
}

#[test]
fn each_call_for_search_counts() {
    let places = places();
    places.choose(Place::Search);
    places.choose(Place::Search);
    assert!(places.current() == Place::Search && places.search_calls() == 2);
}

#[test]
fn a_second_call_for_search_brings_the_keyboard_again() {
    let places = places();
    places.choose(Place::Search);
    assert!(!places.search_again(), "what was found last time is still there to look at");
    places.choose(Place::Search);
    assert!(places.search_again());
    places.show(Place::Library);
    places.set_path(Place::Search, vec![page(film())]);
    places.find();
    assert!(places.is_at_start(Place::Search) && places.search_again() && places.search_calls() == 3);
}

#[test]
fn searching_for_something_shows_its_results() {
    let places = places();
    places.choose(Place::Search);
    places.set_path(Place::Search, vec![page(film())]);
    places.search("x");
    assert!(places.is_at_start(Place::Search) && places.search_text.get().as_deref() == Some("x") && places.search_calls() == 1);
}
