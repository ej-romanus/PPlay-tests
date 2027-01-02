//! Makes one answer of what several lists say.

use super::{SkipKind, SkipNames, SkipPart};
use crate::player::Chapter;

/// Makes one answer of what several lists say. Their times come from other copies of the film, and some are wrong.
pub struct SkipVote;

struct Group { parts: Vec<SkipPart>, votes: f64 }

impl SkipVote {
    /// - `is_final`: every list has answered, or had its time. Before that it takes two to be sure.
    pub fn settled(found: &[SkipPart], is_final: bool) -> Vec<SkipPart> {
        SkipKind::ALL.iter().flat_map(|kind| settled(found.iter().filter(|part| part.kind == *kind).copied().collect(), *kind, is_final)).collect()
    }

    /// Moves times from another copy to where this one has its marks.
    pub fn fitted(found: &[SkipPart], chapters: &[Chapter]) -> Vec<SkipPart> {
        if chapters.len() < 3 { return found.to_vec() }
        found.iter().map(|part| {
            let mut part = *part;
            let like = chapters.iter().filter(|chapter| {
                (15.0..=240.0).contains(&chapter.length()) && (chapter.length() - part.length()).abs() <= 3.0 && (chapter.start - part.start).abs() <= 45.0
            });
            if let Some(fit) = like.min_by(|one, other| (one.start - part.start).abs().total_cmp(&(other.start - part.start).abs())) {
                (part.start, part.end) = (fit.start, fit.end);
                return part;
            }
            let (start, end) = (part.start, part.end);
            for chapter in chapters {
                if (chapter.start - start).abs() <= 3.0 { part.start = chapter.start }
                if (chapter.start - end).abs() <= 3.0 { part.end = chapter.start }
            }
            part
        }).collect()
    }

    /// Everything known about one film. Its own chapters come before what the lists say.
    pub fn all(found: &[SkipPart], chapters: &[Chapter], length: f64, is_anime: bool) -> Vec<SkipPart> {
        let mut found = SkipVote::fitted(found, chapters);
        let mut all = SkipNames::parts(chapters);
        if is_anime {
            let known: Vec<SkipPart> = all.iter().chain(&found).copied().collect();
            all.extend(SkipNames::unnamed(chapters, length, &known));
        }
        // With several for the same credits, the earliest end keeps the scenes between them.
        found.sort_by(|one, other| other.is_sure.cmp(&one.is_sure).then(one.end.total_cmp(&other.end)));
        for part in found {
            let is_known = all.iter().any(|known| known.kind == part.kind && (known.is_sure && known.kind != SkipKind::Credits || known.overlaps(&part)));
            if !is_known { all.push(part) }
        }
        all.sort_by(|one, other| one.start.total_cmp(&other.start));
        all
    }
}

fn settled(found: Vec<SkipPart>, kind: SkipKind, is_final: bool) -> Vec<SkipPart> {
    let is_credits = kind == SkipKind::Credits;
    // Credits may start at any of several names, so overlapping is enough there.
    let is_same = |one: &SkipPart, other: &SkipPart| {
        if is_credits { one.overlaps(other) } else { (one.start - other.start).abs() <= 12.0 && (one.end - other.end).abs() <= 12.0 }
    };
    let (mut left, mut groups) = (found, Vec::<Group>::new());
    while !left.is_empty() {
        let mut best: (Vec<usize>, f64) = (Vec::new(), -1.0);
        for each in &left {
            let same: Vec<usize> = (0..left.len()).filter(|at| left[*at] == *each || is_same(each, &left[*at])).collect();
            // A list counts once, however many times it has.
            let mut said: Vec<(&str, f64)> = Vec::new();
            for part in same.iter().map(|at| &left[*at]) {
                match said.iter_mut().find(|(source, _)| *source == part.source) {
                    Some(one) => one.1 = one.1.max(part.weight),
                    None => said.push((part.source, part.weight)),
                }
            }
            let votes: f64 = said.iter().map(|(_, weight)| weight).sum();
            if votes > best.1 + 0.01 { best = (same, votes) }
        }
        // What isn't even like itself, such as a time that is no number, would stay for ever.
        if best.0.is_empty() { break }
        groups.push(Group { parts: best.0.iter().map(|at| left[*at]).collect(), votes: best.1 });
        let mut at = 0;
        left.retain(|_| { at += 1; !best.0.contains(&(at - 1)) });
    }
    let Some(first) = groups.first() else { return Vec::new() };

    let (rival, is_mixed) = (groups.get(1).map_or(0.0, |group| group.votes), first.parts.iter().any(|part| part.is_mixed));
    let is_sure = !is_mixed && if is_final { first.votes >= 0.89 && (is_credits || first.votes - rival >= 0.49) } else { first.votes >= 1.9 };
    if is_final && !is_sure && !is_mixed && !is_credits && rival >= 0.89 && first.votes + rival - groups.get(2).map_or(0.0, |group| group.votes) >= 1.49 {
        // Two good lists overlap without matching. What both call the opening is safe to skip.
        let (a, b) = (first.parts[0], groups[1].parts[0]);
        let (start, end) = (a.start.max(b.start), a.end.min(b.end));
        if end - start >= 10.0 && end - start >= 0.4 * a.length().min(b.length()) && !b.is_mixed {
            return vec![SkipPart { source: a.source, is_sure: true, ..SkipPart::new(kind, start, end) }];
        }
    }

    groups.iter().enumerate().filter_map(|(at, group)| {
        if at > 0 {
            // Next to a good one, a weak guess isn't worth a button. One list may have credits in two parts, with a scene between.
            let is_trusted = || group.parts.iter().any(|part| first.parts.iter().any(|one| one.source == part.source));
            if if is_credits { !is_trusted() } else { is_sure || group.votes < first.votes - 0.49 } { return None }
        }
        // The middle end, or the earlier of two: landing a little early beats missing something.
        let mut ends: Vec<&SkipPart> = group.parts.iter().collect();
        ends.sort_by(|one, other| one.end.total_cmp(&other.end));
        let mut pick = *ends[if is_credits { 0 } else { (ends.len() - 1) / 2 }];
        if is_credits {
            let mut starts: Vec<f64> = group.parts.iter().map(|part| part.start).collect();
            starts.sort_by(f64::total_cmp);
            let start = starts[starts.len() / 2];
            if start < pick.end - 2.0 { pick.start = start }
        }
        (pick.is_sure, pick.is_agreed) = (is_sure, group.votes >= 1.9);
        Some(pick)
    }).collect()
}
