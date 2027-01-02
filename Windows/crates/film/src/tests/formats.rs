//! Every kind of file: what is in it, all of it from start to end, and places in it.

use std::time::Instant;

use pplay_reel::{Packet, Seconds, Stop};

use super::site::{Site, film, path};
use crate::{Film, Source, Step};

pub fn source(url: &str, near: Seconds) -> Source { Source { url: url.into(), near, ..Source::default() } }

/// The next packet, or none at the end.
pub fn next(film: &mut Film) -> Option<Packet> {
    loop { match film.next().unwrap() { Step::Packet(packet) => return Some(packet), Step::End => return None, _ => {} } }
}
/// A picture, as far as it matters here.
#[derive(Clone, Debug, PartialEq)]
pub struct Shown { pub at: i64, pub is_key: bool, pub size: usize }
pub fn pictures(film: &mut Film, most: usize) -> Vec<Shown> {
    let (lead, mut all) = (film.lead, Vec::new());
    while all.len() < most && let Some(packet) = next(film) {
        if packet.stream == lead { all.push(Shown { at: (packet.at * 1000.0).round() as i64, is_key: packet.is_key, size: packet.data.bytes().len() }) }
    }
    all
}
const ALL: [&str; 33] = ["anime.mkv", "av1.mkv", "counts.mkv", "counts.mp4", "cut.ts", "cuts.mp4", "deep.mkv", "dolby.mkv", "dts.mp4", "full.mkv", "h264.flv",
    "h264.ts", "halves.mkv", "halves.mp4", "hevc.m2ts",
    "large.mkv", "late.mkv", "longsound.mkv", "mpeg2.mpg", "mute.mkv", "open.mkv", "prores.mov", "rarekeys.ts", "talk.mkv", "talk.mp4", "truehd.mp4",
        "turned.mp4", "unfinished.mkv", "unlabelled.mp4", "vp9.webm",
    "whole.mkv", "wmv2.wmv", "xvid.avi"];

/// Jumps there, and says what is wrong with what comes.
pub fn lands(film: &mut Film, all: &[Shown], to: Seconds) -> Result<(), String> {
    let began = Instant::now();
    let serial = film.jump(to, true).map_err(|fault| fault.to_string())?;
    let first = loop {
        let Some(packet) = next(film) else { return Err("nothing comes".into()) };
        if packet.serial != serial { return Err("it has an old number".into()) }
        if packet.stream == film.lead { break packet }
    };
    let (at, limit) = ((first.at * 1000.0).round() as i64, (to * 1000.0) as i64);
    let best = all.iter().filter(|one| one.is_key && one.at <= limit + 1).map(|one| one.at).max().or(all.iter().find(|one| one.is_key).map(|one| one.at))
        .unwrap_or(0);
    // What each picture of a disc is given for a time is counted from where it is read.
    if film.about().container == "mpeg" { return if all.iter().any(|one| one.is_key && (one.at - at).abs() < 150) && (at <= limit + 5 || to < 0.1)
        && at > best - 1000 { Ok(()) } else { Err(format!("it starts at {at} and not at {best}")) } }
    if (at - best).abs() > 2 { return Err(format!("it starts at {at} and not at {best}, {:?}", began.elapsed())) }
    let from = all.iter().position(|one| (one.at - best).abs() < 3 && one.is_key).unwrap_or(0);
    let more = pictures(film, 30);
    let right = &all[from + 1..(from + 1 + more.len()).min(all.len())];
    if !more.iter().zip(right).all(|(one, other)| (one.at - other.at).abs() < 3 && one.size == other.size) {
        return Err(format!("what follows {best} isn’t right: {:?} and not {:?}", &more[..more.len().min(5)], &right[..right.len().min(5)])) }
    Ok(())
}

#[test]
fn all_of_every_format_and_places_in_it() {
    let mut wrong = Vec::new();
    for name in ALL {
        let site = Site::new(film(name));
        let stop = Stop::new();
        let began = Instant::now();
        let mut whole = match Film::open(&source(&path(name), 0.0), &stop) { Ok(film) => film,
            Err(fault) => { wrong.push(format!("{name}: {fault}")); continue } };
        let all = pictures(&mut whole, usize::MAX);
        let about = whole.about().clone();
        let last = all.iter().map(|one| one.at).max().unwrap_or(0) as f64 / 1000.0;
        let first = all.iter().map(|one| one.at).min().unwrap_or(0) as f64 / 1000.0;
        if std::env::var("SHOW").is_ok() { println!("{name}: {} {:.2} s, {:.3} to {last:.3}, {} pictures, {} keys, {:.3} fps, {:?}, {} streams, {:?}, {:?}",
            about.container, about.length, first, all.len(),
            all.iter().filter(|one| one.is_key).count(), about.fps, about.film, about.streams.len(), whole.map.way, began.elapsed()) }
        if all.is_empty() || first.abs() > 0.3 && !["late.mkv", "open.mkv", "cut.ts"].contains(&name) || (last - about.length).abs() > 2.0
            && !["longsound.mkv", "rarekeys.ts"].contains(&name) { wrong.push(format!("{name}: its times are wrong")) }
        let mut net = Film::open(&source(&site.link("film"), 0.0), &stop).unwrap();
        if pictures(&mut net, usize::MAX) != all { wrong.push(format!("{name}: it is another from the net")) }
        drop(net);
        for part in [0.55, 0.2, 0.97, 0.0, 1.0, 0.7, 0.35] {
            let to = about.length * part;
            if let Err(problem) = lands(&mut whole, &all, to) { wrong.push(format!("{name} at {to:.2}: {problem}")) }
        }
        for part in [0.6, 0.15, 0.9] {
            let to = about.length * part;
            let mut net = Film::open(&source(&site.link(&format!("film{part}")), to), &stop).unwrap();
            let at = pictures(&mut net, 1)[0].at;
            if at > (to * 1000.0) as i64 + 40 && at != all.iter().find(|one| one.is_key).unwrap()
                .at { wrong.push(format!("{name}: opened at {to:.2} it starts at {at}")) }
            if let Err(problem) = lands(&mut net, &all, to * 0.9) { wrong.push(format!("{name} from the net at {:.2}: {problem}", to * 0.9)) }
        }
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}
