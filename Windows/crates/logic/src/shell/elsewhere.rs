//! Notices when the viewer went on with something on another device, so that this one can offer to take over from there.

use std::cell::RefCell;
use std::sync::Arc;

use pplay_base::{Date, Settings, Signal};
use rustc_hash::FxHashSet;
use serde::{Deserialize, Serialize};

use crate::core::{AccountState, Core, KeptTitle, Phase};
use crate::home::{HomeKept, HomeShown};
use crate::shell::Stage;

/// The account knows where the viewer is in every film, whatever device it was on.
#[derive(Default)]
pub struct Elsewhere {
    /// What was watched there last. `None` when that was here.
    found: Signal<Option<KeptTitle>>,
    /// Whose list this device knows, and every place in it.
    known: RefCell<Option<Known>>,
    /// What played here last, and until when its place still moves because of that.
    own: RefCell<Option<(String, Until)>>,
}

/// Nothing in it says what was watched.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
struct Known { owner: String, places: FxHashSet<String> }

#[derive(Clone, Copy, Debug, PartialEq)]
enum Until { Open, EndedLastTime, At(Date) }

const KEY: &str = "KnownPlaces";
const OPEN_KEY: &str = "OpenPlace";
/// The last place is written down a moment after the film has closed.
const SETTLES: f64 = 20.0;

pplay_base::shared!(Elsewhere);

/// What is on now, for `Elsewhere::turns`. While something plays its place changes all the time, and that isn't even looked at.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct ElsewhereTurn { playing: Option<String>, kept: Arc<Vec<KeptTitle>>, owner: Option<String>, is_ready: bool }

impl ElsewhereTurn {
    pub fn now(core: &Core, stage: &Stage) -> ElsewhereTurn {
        if let Some(showing) = stage.showing.get() {
            return ElsewhereTurn { playing: Some(showing.title.with(|title| title.as_ref().map(|title| title.id.clone())).unwrap_or_default()), ..ElsewhereTurn::default() }
        }
        let (state, email) = core.account.with(|account| (account.state, account.email.clone()));
        if core.phase.get() != Phase::Ready || state == AccountState::SigningIn { return ElsewhereTurn::default() }
        ElsewhereTurn { playing: None, kept: core.continue_watching.get(), owner: (state == AccountState::SignedIn).then(|| HomeShown::owner_of(email.as_deref())), is_ready: true }
    }
}

impl Elsewhere {
    pub fn new() -> Elsewhere {
        let elsewhere = Elsewhere::default();
        elsewhere.known.replace(Settings::json(KEY));
        // Still there when PPlay ended in the middle of it. What was saved then is in the very first list, and what comes later is from elsewhere.
        elsewhere.own.replace(Settings::text(OPEN_KEY).map(|title| (title, Until::EndedLastTime)));
        elsewhere
    }

    pub fn found(&self) -> Option<KeptTitle> { self.found.get() }

    pub fn turns(&self, now: &ElsewhereTurn) {
        match &now.playing { Some(playing) => self.plays(playing), None => if now.is_ready { self.look(&now.kept, now.owner.as_deref(), Date::now()) } }
    }

    /// Something plays here, so what moves now moves because of that.
    pub fn plays(&self, title: &str) {
        self.put(None);
        let title = mark(title);
        Settings::set(OPEN_KEY, title.as_str());
        self.own.replace(Some((title, Until::Open)));
    }

    /// Looks at what the viewer is in the middle of, the last one first. Not while something plays here.
    /// - `owner`: whose it is. `None` for a guest, whose places no other device knows.
    pub fn look(&self, kept: &[KeptTitle], owner: Option<&str>, now: Date) {
        let Some(owner) = owner else { self.put(None); return self.keep(None) };
        // An account that has just signed in, or its list is still on its way.
        let Some(first) = kept.first() else { return };
        let (before, is_own) = (self.known.borrow().clone(), self.is_own(first, now));
        self.keep(Some(Known { owner: owner.to_owned(), places: kept.iter().map(place).collect() }));
        let Some(before) = before.filter(|before| before.owner == owner && !is_own) else { return self.put(None) };
        // Whoever has only a new episode waiting, or finished one, isn't in the middle of anything.
        if (HomeKept { title: first.clone(), about: None }).has_started() && !before.places.contains(&place(first)) {
            self.put(Some(first.clone()))
        } else if self.found.peek_with(|found| found.as_ref().is_some_and(|found| found.id != first.id || found.video != first.video)) { self.put(None) }
    }

    fn is_own(&self, title: &KeptTitle, now: Date) -> bool {
        let Some((last, until)) = self.own.borrow().clone() else { return false };
        match until {
            // It has just closed.
            Until::Open => { self.own.replace(Some((last.clone(), Until::At(now + SETTLES)))); Settings::remove(OPEN_KEY) }
            Until::EndedLastTime => { self.own.replace(None); Settings::remove(OPEN_KEY) }
            Until::At(until) if until < now => { self.own.replace(None); return false }
            Until::At(_) => {}
        }
        last == mark(&title.id)
    }

    /// The viewer doesn't want to go on with it here.
    pub fn close(&self) { self.put(None) }

    #[cfg(debug_assertions)]
    pub fn pretend(&self, title: KeptTitle) { self.put(Some(title)) }

    fn put(&self, found: Option<KeptTitle>) { if self.found.peek_with(|now| *now != found) { self.found.set(found) } }

    fn keep(&self, next: Option<Known>) {
        if *self.known.borrow() == next { return }
        match &next { Some(next) => Settings::set_json(KEY, next), None => Settings::remove(KEY) }
        self.known.replace(next);
    }
}

/// In thousandths, because the account counts a little differently than this device.
fn place(title: &KeptTitle) -> String { mark(&format!("{} {} {}", title.id, title.video.as_deref().unwrap_or_default(), (title.progress * 1000.0).round() as i64)) }

/// Always the same for the same words.
fn mark(text: &str) -> String { format!("{:x}", text.bytes().fold(0xcbf2_9ce4_8422_2325_u64, |hash, byte| (hash ^ u64::from(byte)).wrapping_mul(0x100_0000_01b3))) }

#[cfg(test)]
mod tests {
    use super::*;
    use crate::core::PosterShape;

    fn start() -> Date { Date::from_1970(1_800_000_000.0) }

    fn kept(id: &str, progress: f64, video: Option<&str>) -> KeptTitle {
        KeptTitle { id: id.into(), r#type: "movie".into(), name: format!("Film {id}"), shape: PosterShape::Poster, video: video.map(str::to_owned), progress, left: Some(1800.0), ..KeptTitle::default() }
    }
    fn found(elsewhere: &Elsewhere) -> Option<String> { elsewhere.found().map(|found| found.id) }
    fn look(elsewhere: &Elsewhere, all: &[(&str, f64)], owner: Option<&str>, after: f64) {
        elsewhere.look(&all.iter().map(|(id, progress)| kept(id, *progress, None)).collect::<Vec<_>>(), owner, start() + after)
    }

    #[test]
    fn a_film_that_moved_on_another_device_is_offered() {
        Settings::alone();
        let elsewhere = Elsewhere::new();
        look(&elsewhere, &[("a", 0.2), ("b", 0.5)], Some("me"), 0.0);
        assert_eq!(found(&elsewhere), None);
        look(&elsewhere, &[("b", 0.7), ("a", 0.2)], Some("me"), 0.0);
        assert_eq!(found(&elsewhere).as_deref(), Some("b"));
        // It stays until something is done about it.
        look(&elsewhere, &[("b", 0.7), ("a", 0.2)], Some("me"), 0.0);
        assert_eq!(found(&elsewhere).as_deref(), Some("b"));
        elsewhere.close();
        look(&elsewhere, &[("b", 0.7), ("a", 0.2)], Some("me"), 0.0);
        assert_eq!(found(&elsewhere), None);
    }

    #[test]
    fn it_is_known_after_a_restart() {
        Settings::alone();
        look(&Elsewhere::new(), &[("a", 0.2)], Some("me"), 0.0);
        let later = Elsewhere::new();
        look(&later, &[("a", 0.2)], Some("me"), 0.0);
        assert_eq!(found(&later), None);
        look(&later, &[("a", 0.3)], Some("me"), 0.0);
        assert_eq!(found(&later).as_deref(), Some("a"));
    }

    #[test]
    fn what_played_here_is_no_news() {
        Settings::alone();
        let elsewhere = Elsewhere::new();
        look(&elsewhere, &[("a", 0.2)], Some("me"), 0.0);
        elsewhere.plays("a");
        look(&elsewhere, &[("a", 0.2)], Some("me"), 0.0);
        // The last place comes a moment after the film has closed.
        look(&elsewhere, &[("a", 0.4)], Some("me"), 2.0);
        assert_eq!(found(&elsewhere), None);
        look(&elsewhere, &[("a", 0.6)], Some("me"), 3600.0);
        assert_eq!(found(&elsewhere).as_deref(), Some("a"));
    }

    /// Its last place was saved, but this list never saw it.
    #[test]
    fn a_film_that_pplay_ended_in_is_no_news() {
        Settings::alone();
        let first = Elsewhere::new();
        look(&first, &[("a", 0.2)], Some("me"), 0.0);
        first.plays("a");
        let next = Elsewhere::new();
        look(&next, &[("a", 0.4)], Some("me"), 0.0);
        assert_eq!(found(&next), None);
        // The account's answer comes right after that.
        look(&next, &[("a", 0.6)], Some("me"), 2.0);
        assert_eq!(found(&next).as_deref(), Some("a"));
    }

    #[test]
    fn only_what_they_are_in_the_middle_of_counts() {
        Settings::alone();
        let elsewhere = Elsewhere::new();
        look(&elsewhere, &[("a", 0.2), ("b", 0.0)], Some("me"), 0.0);
        // A new episode came out, or was only put first.
        elsewhere.look(&[kept("b", 0.000_01, Some("b:2")), kept("a", 0.2, None)], Some("me"), start());
        assert_eq!(found(&elsewhere), None);
        // Something further down isn't what they watched last.
        look(&elsewhere, &[("a", 0.2), ("c", 0.5)], Some("me"), 0.0);
        assert_eq!(found(&elsewhere), None);
    }

    #[test]
    fn another_account_starts_anew() {
        Settings::alone();
        let elsewhere = Elsewhere::new();
        look(&elsewhere, &[("a", 0.2)], Some("me"), 0.0);
        look(&elsewhere, &[("b", 0.2)], Some("you"), 0.0);
        assert_eq!(found(&elsewhere), None);
        look(&elsewhere, &[("b", 0.3)], Some("you"), 0.0);
        assert_eq!(found(&elsewhere).as_deref(), Some("b"));
        look(&elsewhere, &[("b", 0.3)], None, 0.0);
        assert_eq!(found(&elsewhere), None);
        look(&elsewhere, &[("b", 0.4)], Some("you"), 0.0);
        assert_eq!(found(&elsewhere), None);
    }

    #[test]
    fn what_is_kept_names_no_title() {
        Settings::alone();
        let elsewhere = Elsewhere::new();
        look(&elsewhere, &[("tt9000001", 0.2)], Some("me"), 0.0);
        elsewhere.plays("tt9000001");
        let kept = [Settings::data(KEY).map(|data| String::from_utf8_lossy(&data).into_owned()), Settings::text(OPEN_KEY)];
        assert!(kept.iter().all(|one| one.as_ref().is_some_and(|one| !one.contains("tt9000001"))), "{kept:?}");
    }
}
