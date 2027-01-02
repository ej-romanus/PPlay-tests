//! Public lists of when openings and credits are, which viewers fill in.

use pplay_base::kept_enum;
use serde_json::{Map, Value};

use super::{SkipKind, SkipPart, VideoNumber};
use crate::anime::Site;
use crate::core::Url;

kept_enum!(
    /// Public lists of when openings and credits are, which viewers fill in. Each is asked by a title's number, and nothing else
    /// about the viewer or the source goes there.
    pub enum SkipList { TheIntroDB = "TheIntroDB", IntroDB = "IntroDB", SkipDB = "SkipDB", IntroHater = "IntroHater", AniSkip = "AniSkip" }
);

#[derive(Clone, Debug, Default, PartialEq)]
pub struct SkipAnswer {
    pub parts: Vec<SkipPart>,
    /// Someone checked that there is none.
    pub has_no_opening: bool,
}

type Entry = Map<String, Value>;

const KINDS: [(&str, SkipKind); 5] =
    [("intro", SkipKind::Opening), ("recap", SkipKind::Recap), ("outro", SkipKind::Credits), ("credits", SkipKind::Credits), ("preview", SkipKind::Preview)];

impl SkipList {
    // MARK: What to ask

    /// The lists that know titles by their number on IMDb or TMDB.
    pub fn addresses(video: &VideoNumber, length: f64) -> Vec<(SkipList, Url)> {
        let is_imdb = video.site == Site::Imdb;
        if !(is_imdb || video.site == Site::Tmdb) || video.is_series && video.episode.unwrap_or(0) <= 0 { return Vec::new() }
        let (season, episode) = (video.season.unwrap_or(1).to_string(), video.episode.unwrap_or(0).to_string());
        let place = |mut more: Vec<(&'static str, String)>| {
            if video.is_series { more.extend([("season", season.clone()), ("episode", episode.clone())]) }
            more
        };
        let number = || video.number.clone();
        let mut asked = vec![(if is_imdb { "imdb_id" } else { "tmdb_id" }, number())];
        if length > 0.0 { asked.push(("duration_ms", ((length * 1000.0) as i64).to_string())) }
        let mut all = vec![(SkipList::TheIntroDB, url("https://api.theintrodb.org/v4/media", place(asked)))];
        if is_imdb {
            let mut asked = vec![("imdb_id", number())];
            if !video.is_series { asked.push(("is_movie", "true".to_owned())) }
            all.push((SkipList::IntroDB, url("https://api.introdb.app/segments", place(asked))));
            let mut asked = vec![("imdb_id", number())];
            if length > 0.0 { asked.push(("duration", (length as i64).to_string())) }
            all.push((SkipList::SkipDB, url("https://api.skipdb.tv/api/segments", place(asked))));
            if video.is_series && video.season.unwrap_or(1) > 0 {
                all.push((SkipList::IntroHater, Url::parse(&format!("https://introhater.com/api/v1/segments/{}:{season}:{episode}", video.number)).ok()));
            }
        }
        all.into_iter().filter_map(|(list, url)| Some((list, url?))).collect()
    }

    /// By MyAnimeList's number. Length 0 asks for every copy: asking for this one's finds nothing if it is a little off.
    pub fn ani_skip(anime: i64, episode: i64) -> Option<Url> {
        let types = "types=op&types=ed&types=recap&types=mixed-op&types=mixed-ed";
        Url::parse(&format!("https://api.aniskip.com/v2/skip-times/{anime}/{episode}?{types}&episodeLength=0")).ok()
    }

    // MARK: What they answer

    pub fn read(self, json: Option<&Value>, video: &VideoNumber, length: f64) -> SkipAnswer {
        let inside = |name: &str| json.and_then(|json| json.get(name));
        let mut answer = match self {
            SkipList::TheIntroDB | SkipList::IntroDB => self.entries(json.and_then(Value::as_object), length),
            SkipList::SkipDB => self.entries(inside("segments").and_then(Value::as_object), length),
            SkipList::IntroHater => self.intro_hater(json.and_then(objects).unwrap_or_default(), video),
            SkipList::AniSkip => self.ani_skip_parts(inside("results").and_then(objects).unwrap_or_default(), length),
        };
        answer.parts = answer.parts.into_iter().filter_map(|part| checked(part, length)).collect();
        answer
    }

    /// Each kind is one entry, a list of them, or absent. Credits can be open at the end.
    fn entries(self, json: Option<&Entry>, length: f64) -> SkipAnswer {
        let Some(json) = json else { return SkipAnswer::default() };
        let mut answer = SkipAnswer { parts: Vec::new(), has_no_opening: json.get("no_intro").is_some_and(is_true) };
        for (name, kind) in KINDS {
            let Some(found) = json.get(name) else { continue };
            for entry in objects(found).unwrap_or_else(|| found.as_object().into_iter().collect()) {
                if SkipList::number(entry.get("confidence")).is_some_and(|sureness| sureness < 0.5) { continue }
                let said = |part: &str, unit: &str| entry.get(&format!("{part}_{unit}"));
                let seconds = |part: &str| SkipList::number(said(part, "ms")).map(|time| time / 1000.0).or_else(|| SkipList::number(said(part, "sec")));
                let is_open = |part: &str| said(part, "ms").is_some_and(Value::is_null) || said(part, "sec").is_some_and(Value::is_null);
                let start = seconds("start").or_else(|| (kind != SkipKind::Credits && is_open("start")).then_some(0.0));
                let end = seconds("end").or_else(|| (kind == SkipKind::Credits && is_open("end") && length > 0.0).then_some(length));
                let (Some(start), Some(end)) = (start, end) else { continue };
                if kind == SkipKind::Opening && start == 0.0 && end == 0.0 { answer.has_no_opening = true }
                // SkipDB says when its times come from a copy too different to trust.
                let is_far = entry.get("match").and_then(Value::as_str) == Some("out-of-range");
                answer.parts.push(SkipPart { source: self.raw(), weight: if is_far { 0.4 } else { 1.0 }, ..SkipPart::new(kind, start, end) });
            }
        }
        answer
    }

    fn intro_hater(self, json: Vec<&Entry>, video: &VideoNumber) -> SkipAnswer {
        let id = format!("{}:{}:{}", video.number, video.season.unwrap_or(1), video.episode.unwrap_or(0));
        let parts = json.into_iter().filter_map(|entry| {
            if entry.get("videoId").and_then(Value::as_str) != Some(&id) { return None }
            let kind = match entry.get("label")?.as_str()?.to_lowercase().as_str() {
                "intro" | "opening" => SkipKind::Opening,
                "recap" => SkipKind::Recap,
                "outro" | "credits" => SkipKind::Credits,
                "preview" => SkipKind::Preview,
                _ => return None,
            };
            let (start, end) = (SkipList::number(entry.get("start"))?, SkipList::number(entry.get("end"))?);
            // One time for a whole series misses every episode that starts with a scene.
            if entry.get("seriesSkip").is_some_and(is_true) || SkipList::number(entry.get("reportCount")).unwrap_or(0.0) != 0.0 { return None }
            // It answers this for unrelated series. Nobody timed that.
            if kind == SkipKind::Opening && (start - 116.0).abs() < 1.0 && (end - 206.0).abs() < 1.0 { return None }
            Some(SkipPart { source: self.raw(), weight: 0.5, ..SkipPart::new(kind, start, end) })      // often far from the others
        });
        SkipAnswer { parts: parts.collect(), has_no_opening: false }
    }

    fn ani_skip_parts(self, results: Vec<&Entry>, length: f64) -> SkipAnswer {
        let parts = results.into_iter().filter_map(|entry| {
            let name = entry.get("skipType")?.as_str()?;
            let kind = match name {
                "op" | "mixed-op" => SkipKind::Opening,
                "ed" | "mixed-ed" => SkipKind::Credits,
                "recap" => SkipKind::Recap,
                _ => return None,
            };
            let times = entry.get("interval")?;
            let (start, end) = (SkipList::number(times.get("startTime"))?, SkipList::number(times.get("endTime"))?);
            let off = if length > 0.0 { (SkipList::number(entry.get("episodeLength")).unwrap_or(0.0) - length).abs() } else { 0.0 };
            let weight = if off <= 15.0 { 1.0 } else { 0.4 };
            Some(SkipPart { source: self.raw(), weight, is_mixed: name.starts_with("mixed"), ..SkipPart::new(kind, start, end) })
        });
        SkipAnswer { parts: parts.collect(), has_no_opening: false }
    }

    /// A yes counts as 1, as it does in the Swift app.
    pub fn number(value: Option<&Value>) -> Option<f64> { match value? { Value::Bool(is) => Some(f64::from(*is)), value => value.as_f64() } }
}

/// Only of a list that has nothing else in it.
pub(super) fn objects(value: &Value) -> Option<Vec<&Entry>> { value.as_array()?.iter().map(Value::as_object).collect() }

fn is_true(value: &Value) -> bool { SkipList::number(Some(value)) == Some(1.0) }

fn url(address: &str, mut query: Vec<(&str, String)>) -> Option<Url> {
    query.sort_by_key(|(name, _)| *name);
    Url::parse_with_params(address, query).ok()
}

/// Times that can't be right are left out. Someone else's copy can run a little longer than this one.
fn checked(mut part: SkipPart, length: f64) -> Option<SkipPart> {
    let is_credits = part.kind == SkipKind::Credits;
    if !(part.start.is_finite() && part.end.is_finite() && part.start >= 0.0) { return None }
    if length > 0.0 {
        if part.end > length + 5.0 && !(is_credits && part.start < length - 10.0) { return None }
        part.end = part.end.min(length);
    }
    (part.length() > 2.0 && part.length() <= if is_credits { 900.0 } else { 300.0 }).then_some(part)
}
