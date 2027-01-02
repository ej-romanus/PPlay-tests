//! What Play goes for among the sources of a title.

use super::{DataLimit, DearData, SourceChoice, WantedFile};
use crate::anime::{AnimeAdvice, AnimeNumber, ReleaseAdvice};
use crate::core::Details;
use crate::player::{PlaybackSettings, tracks::Origin};
use crate::shell::TitleRef;
use pplay_base::settings::Value;
use pplay_base::{Date, Setting, Settings, kept_enum, tr};
use rustc_hash::{FxHashMap, FxHashSet};
use std::collections::BTreeMap;

kept_enum!(
    /// What Play goes for among the sources of a title. Saved, and the same for every title.
    pub enum SourceAim {
        /// The best picture and sound there is, however large the file.
        Quality = "quality",
        /// Starts soon and plays on without stops: light, and decoded by the hardware.
        Compatibility = "compatibility",
    }
);

impl SourceAim {
    pub const KEY: &'static str = "SourceAim";
    pub const SETTING: Setting<SourceAim> = Setting::new(SourceAim::KEY, SourceAim::Quality);
    pub fn saved() -> SourceAim { SourceAim::SETTING.get() }

    pub fn name(self) -> String {
        match self {
            SourceAim::Quality => tr!("Best quality"),
            SourceAim::Compatibility => tr!("Best compatibility"),
        }
    }
}

/// How the sources of one title are put in order.
#[derive(Clone, Debug, PartialEq)]
pub struct SourceTaste {
    pub aim: SourceAim,
    /// The one used last goes before all others.
    pub keeps_last: bool,
    /// For an anime, the copies that SeaDex recommends. They lead when the aim is quality.
    pub advice: Option<ReleaseAdvice>,
    /// On mobile data. What goes past it comes after everything else.
    pub limit: DataLimit,
    /// What it should be, so that a file of another series isn't taken for it.
    pub film: Option<WantedFile>,
    /// The languages that the viewer can follow it in: its own, and the one that films start in for them. Each once, by their codes. Empty when
    /// the first isn't known.
    pub tongues: Vec<String>,
    /// What was tried already and didn't play.
    pub given_up: GivenUp,
    /// The size of the file that didn't arrive fast enough. A clearly smaller one takes over, in the same resolution if there is one.
    pub too_large: Option<i64>,
    /// It goes onto the device. So it plays without a connection, and the larger of two copies that are alike is the better one.
    pub is_kept: bool,
    /// The largest file there is room for on the device, where a light one doesn't have the resolution.
    pub room: i64,
    /// A larger one isn't light any more. Among those of one resolution it comes after the others when the aim is compatibility.
    pub light: i64,
    /// The viewer wants no larger files on the device. Those come after all others, whatever their resolution.
    pub cap: Option<i64>,
}

impl Default for SourceTaste { fn default() -> SourceTaste { SourceTaste::new(SourceAim::Quality) } }

impl SourceTaste {
    pub fn new(aim: SourceAim) -> SourceTaste {
        SourceTaste { aim, keeps_last: false, advice: None, limit: DataLimit::None, film: None, tongues: vec![], given_up: GivenUp::default(), too_large: None,
                      is_kept: false, room: 0, light: 25 << 30, cap: None }
    }

    /// On the window's thread.
    /// - `video`: the film or episode that it is about, if it isn't the title's own.
    /// - `details`: the title's, once they are here.
    pub fn saved(title: &TitleRef, video: Option<&str>, aim: SourceAim, details: Option<&Details>) -> SourceTaste {
        let video = video.or(title.video.as_deref());
        let played = video.unwrap_or(&title.id);
        let advice = AnimeAdvice::shared().known(Some(played));
        let countries = details.map_or(&[][..], |details| &details.countries);
        let has_genre = |name: &str| details.is_some_and(|details| details.genres.iter().any(|genre| genre.to_lowercase() == name));
        let is_anime = advice.is_some() || title.r#type == "anime" || AnimeNumber::of(played).is_some_and(|number| number.site.is_for_anime())
            || has_genre("anime")
            || has_genre("animation") && Origin::languages(countries).first() == Some(&"ja");
        SourceTaste {
            keeps_last: KeptSources::has(&title.id) || KeptSources::has_lately(played, Date::now()), advice, limit: DearData::shared().limit(),
            film: Some(WantedFile::of(title, video, details.and_then(|details| details.release.as_deref()))),
            tongues: SourceTaste::tongues(countries, is_anime, PlaybackSettings::sound().as_deref(), PlaybackSettings::wants_japanese_anime()),
            too_large: SlowSizes::of(&title.id, Date::now()), ..SourceTaste::new(aim)
        }
    }

    pub fn tongues(countries: &[impl AsRef<str>], is_anime: bool, sound: Option<&str>, wants_japanese_anime: bool) -> Vec<String> {
        let mut own = Origin::languages(countries);
        // Its catalogue mostly leaves the country out.
        if is_anime && wants_japanese_anime && (own.is_empty() || own.contains(&"ja")) { return vec!["ja".to_owned()] }
        if own.is_empty() { return vec![] }
        if let Some(sound) = sound && !own.contains(&sound) { own.push(sound) }
        own.sort_unstable();
        own.into_iter().map(str::to_owned).collect()
    }
}

/// The files of one film that were tried and didn't play. Several add-ons can have the same file, and an add-on that is asked again
/// can have another name for it.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct GivenUp {
    times: FxHashMap<String, i64>,
    /// So many files never showed a picture.
    dead: usize,
    /// Those, with the add-on that gave each.
    places: FxHashSet<String>,
}

impl GivenUp {
    pub fn dead(&self) -> usize { self.dead }

    /// It never showed a picture.
    pub fn died(&mut self, choice: &SourceChoice) {
        let times = self.times.entry(choice.file_key()).or_default();
        if *times == 0 { self.dead += 1 }
        *times += 1;
        self.places.insert(GivenUp::place(choice));
    }

    pub fn has_died(&self, choice: &SourceChoice) -> bool { !self.places.is_empty() && self.places.contains(&GivenUp::place(choice)) }

    /// The viewer didn't want it, so nobody else's copy of it either.
    pub fn was_left(&mut self, choice: &SourceChoice) { self.times.insert(choice.file_key(), 2); }

    /// 0 for one that is worth a try. 1 where another add-on's link to the same file may work, and 2 where nothing speaks for it.
    pub fn level(&self, choice: &SourceChoice) -> i64 {
        if self.times.is_empty() { return 0 }
        let Some(times) = self.times.get(&choice.file_key()) else { return 0 };
        if *times > 1 || self.has_died(choice) { 2 } else { 1 }
    }

    fn place(choice: &SourceChoice) -> String { format!("{}\n{}", choice.addon, choice.file_key()) }
}

const DAY: f64 = 24.0 * 60.0 * 60.0;

/// The titles that stay with the source they were played from last, and a series with its like for the next episode: the
/// viewer picked it, or left the one before it. What Play found by itself isn't kept, so a better one can take over.
pub struct KeptSources;

impl KeptSources {
    const KEY: &'static str = "KeptSources";

    fn titles() -> Vec<String> { Settings::texts(KeptSources::KEY).unwrap_or_default() }

    pub fn has(title: &str) -> bool {
        Settings::with(KeptSources::KEY, |kept| matches!(kept, Some(Value::List(list)) if list.iter().any(|one| one.as_text() == Some(title))))
    }

    pub fn set(title: &str, is_kept: bool) {
        let mut titles = KeptSources::titles();
        let was_kept = titles.iter().any(|one| one == title);
        if !is_kept && !was_kept { return }
        titles.retain(|one| one != title);
        if is_kept {
            if titles.len() > 299 { titles.drain(..titles.len() - 299); }
            titles.push(title.to_owned());
        }
        Settings::set(KeptSources::KEY, titles);
        if is_kept != was_kept { KeptSources::change() }
    }

    /// Goes up with every change, for the lists that have to be sorted again.
    pub const CHANGE_KEY: &'static str = "KeptSourcesChange";
    fn change() { Settings::set(KeptSources::CHANGE_KEY, KeptSources::changes_now().wrapping_add(1)) }
    /// Notes the reader, as every setting does.
    pub fn changes() -> i64 { Settings::int(KeptSources::CHANGE_KEY).unwrap_or(0) }
    fn changes_now() -> i64 { pplay_base::untracked(KeptSources::changes) }

    // For a day

    const DAY_KEY: &'static str = "SourcesOfToday";

    /// The better source of this film or episode didn't open. Whoever goes on with it soon gets what did, without waiting for the
    /// other one again. By tomorrow that one may be back, and the next episode's is another file anyway.
    pub fn set_lately(video: &str, now: Date) {
        let mut times = KeptSources::lately(now);
        times.insert(video.to_owned(), Value::Float(now.since_1970()));
        Settings::set(KeptSources::DAY_KEY, times);
        KeptSources::change();
    }

    pub fn has_lately(video: &str, now: Date) -> bool { KeptSources::lately(now).contains_key(video) }

    fn lately(now: Date) -> BTreeMap<String, Value> {
        young(KeptSources::DAY_KEY, |value| value.as_float().is_some_and(|at| (now.since_1970() - at).abs() < DAY))
    }

    /// The best one leads again, whatever was used before.
    pub fn free(title: &str, video: &str) {
        SlowSizes::set(title, None, Date::now());
        let mut times = KeptSources::lately(Date::now());
        if times.remove(video).is_some() {
            Settings::set(KeptSources::DAY_KEY, times);
            KeptSources::change();
        }
        KeptSources::set(title, false);
    }
}

/// How large the file was that came too slowly, by the title. The connection is another one tomorrow, so it is forgotten after a day.
pub struct SlowSizes;

impl SlowSizes {
    const KEY: &'static str = "SlowSizes";

    pub fn of(title: &str, now: Date) -> Option<i64> {
        match SlowSizes::sizes(now).get(title)? { Value::List(pair) => pair.first()?.as_float().map(|size| size as i64), _ => None }
    }

    pub fn set(title: &str, size: Option<i64>, now: Date) {
        let mut sizes = SlowSizes::sizes(now);
        if size.is_none() && !sizes.contains_key(title) { return }
        match size {
            Some(size) => { sizes.insert(title.to_owned(), Value::List(vec![Value::Float(size as f64), Value::Float(now.since_1970())])); }
            None => { sizes.remove(title); }
        }
        Settings::set(SlowSizes::KEY, sizes);
        KeptSources::change();
    }

    fn sizes(now: Date) -> BTreeMap<String, Value> {
        young(SlowSizes::KEY, |value| match value {
            Value::List(pair) => pair.len() == 2 && pair[1].as_float().is_some_and(|at| (now.since_1970() - at).abs() < DAY),
            _ => false,
        })
    }
}

/// What is kept under a name and still counts.
fn young(key: &str, counts: impl Fn(&Value) -> bool) -> BTreeMap<String, Value> {
    Settings::with(key, |all| match all {
        Some(Value::Map(all)) => all.iter().filter(|(_, value)| counts(value)).map(|(name, value)| (name.clone(), value.clone())).collect(),
        _ => BTreeMap::new(),
    })
}
