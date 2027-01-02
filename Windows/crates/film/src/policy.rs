//! What is decided by numbers alone: how much of a film is kept, what its light means, and how much of a picture's time may be used. Engine/PlaybackPolicy.h
//! without what only mpv or Apple's player needs. What is about when a picture is shown is in `show/pace.rs`.

use pplay_reel::{Seconds, Transfer};

/// Seconds a subtitle file's server may say nothing before others are shown instead.
pub const SUBTITLE_PATIENCE: Seconds = 20.0;

/// How much of a film is kept in memory, in MiB: what is still to come and what has just been shown. `spare` is how much more the system lets the app have,
/// in MiB, or 0. The largest films take 11 MiB a second.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Buffer { pub ahead: u32, pub back: u32 }
pub fn buffer(spare: f64) -> Buffer {
    let ahead = (spare / 8.0).clamp(96.0, 384.0) as u32;
    Buffer { ahead, back: ahead / 3 }
}

/// How many seconds of the film to have at hand, so that it plays on while a server hangs. At twice the speed they are gone in half the time.
pub fn loads_ahead(speed: f64, megabits: f64, is_dear: bool) -> Seconds {
    // 4K can be 100 megabits a second, and a minute of that is too much to hold, also at twice the speed. Mobile data isn't spent on what may never be seen.
    let least = if megabits > 0.0 { (30.0 * speed.max(1.0)).min(3000.0 / megabits).max(30.0) } else { 30.0 * speed.max(1.0) };
    if is_dear || megabits <= 0.0 { least } else { least.max((least * 2.0).min(1200.0 / megabits)) }
}

/// How fast frames are really coming. Files with a varying rate state only one number.
pub fn pace(stated: f64, measured: f64) -> f64 { if (1.0..=300.0).contains(&measured) { measured } else { stated } }

/// 4K, whatever its shape. Wide films have far fewer lines than 2160.
pub fn is_ultra_hd(width: u32, height: u32) -> bool { width >= 3200 || height >= 2000 }

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum Codec { #[default] Other, H264, Hevc, Av1 }
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum Light { #[default] Sdr, Pq, Hlg }
impl Light { pub fn of(transfer: u32) -> Light { match transfer { 16 => Light::Pq, 18 => Light::Hlg, _ => Light::Sdr } } }

/// What a file says about its video before any of it is decoded.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Film {
    pub codec: Codec,
    pub width: u32, pub height: u32, pub bits: u8,
    /// The profile of Dolby Vision, or 0.
    pub dolby: u8,
    /// 4:2:0
    pub is_subsampled: bool,
    pub is_interlaced: bool,
    /// Its pictures may be stored as two halves, each of its own moment, though nothing says so.
    pub halves: bool,
    pub light: Light,
    /// It has to be turned or mirrored before it is shown, as phones store what they film.
    pub is_turned: bool,
}
impl Default for Film {
    fn default() -> Film {
        Film { codec: Codec::Other, width: 0, height: 0, bits: 8, dolby: 0, is_subsampled: true, is_interlaced: false, halves: false, light: Light::Sdr,
            is_turned: false }
    }
}
impl Film {
    pub fn is_large(&self) -> bool { is_ultra_hd(self.width, self.height) }
    pub fn is_known(&self) -> bool { self.codec != Codec::Other && self.width > 0 && self.height > 0 }
}

/// What to tell the display about an HDR video. Some discs, such as those made from HLG masters, leave these at zero, and the 10,000 nit limit of the format
/// stands there then. A display fits the mastering peak to what it can do and ignores the content's own peak, so a film that never uses its mastering
/// display's full range would be dimmed for nothing.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Told { pub nits: f64, pub is_declared: bool }
pub fn light(mastering: f64, content: f64) -> Told {
    let (is_known, is_measured) = ((100.0..9999.0).contains(&mastering), (50.0..9999.0).contains(&content));
    if !is_known { return Told { nits: if is_measured { content.max(1000.0) } else { 1000.0 }, is_declared: is_measured } }
    Told { nits: if is_measured && mastering > 1000.0 { mastering.min(content.max(1000.0)) } else { mastering }, is_declared: true }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum SourceHdr { None, DolbyVision, Plus, Hdr10, Pq, Hlg }
pub fn source_hdr(transfer: Transfer, profile: u8, has_scenes: bool, has_light: bool) -> SourceHdr {
    if profile > 0 { return SourceHdr::DolbyVision }
    match transfer {
        Transfer::Hlg => SourceHdr::Hlg,
        Transfer::Pq if has_scenes => SourceHdr::Plus,
        Transfer::Pq if has_light => SourceHdr::Hdr10,
        Transfer::Pq => SourceHdr::Pq,
        _ => SourceHdr::None,
    }
}

/// Which set of work on the pictures the graphics card has time for.
#[derive(Clone, Copy, Debug, Default)]
pub struct Adaptive { pressure: i32, stable: i32, cooldown: i32 }
impl Adaptive {
    /// More than this for three looks in a row is too much.
    pub const MOST: f64 = 0.93;
    /// How much of a picture's time is used, by drawing and by the networks, which work on later pictures meanwhile. As long as some are there before their
    /// time and none came too late, a few slow seconds of the networks are no reason for a lighter set. They aren't time to spare either.
    pub fn used(chip: f64, network: f64, waiting: i32, late: i32) -> f64 { chip.max(if waiting >= 2
        && late <= 0 { network.min(Adaptive::MOST) } else { network }) }
    /// Evaluate once a second outside buffering and seeks.
    pub fn choose(&mut self, level: i32, ceiling: i32, usage: f64, drops: i32, is_hot: bool) -> i32 {
        if self.cooldown > 0 && !is_hot { self.cooldown -= 1; return level }
        self.pressure = if usage > Adaptive::MOST || drops >= 2 || is_hot { self.pressure + 1 } else { 0 };
        self.stable = if !is_hot && usage > 0.0 && usage < 0.46 && drops == 0 { self.stable + 1 } else { 0 };
        if self.pressure >= 3 || is_hot && self.pressure >= 2 {
            (self.pressure, self.stable, self.cooldown) = (0, 0, 8);
            return (level - 1).max(-1);
        }
        if self.stable >= 30 {
            (self.pressure, self.stable, self.cooldown) = (0, 0, 12);
            return (level + 1).min(ceiling);
        }
        level
    }
}

/// How long a picture may take, in milliseconds. With one in between, each has half of the time. Played slower there is more, but shaders that only fit then
/// would be too much again a moment later. It counts only where PPlay's network for anime makes pictures in between larger as well (`both`), which is allowed
/// for as long as there is time for it.
pub fn time_for(fps: f64, rate: f64, between: bool, both: bool) -> f64 {
    (if between { 500.0 } else { 1000.0 }) / ((if fps > 0.0 { fps } else { 24.0 }) * if both && rate > 0.0 { rate.max(0.1) } else { rate.max(1.0) })
}

/// Pictures in between the film's own, beside PPlay's network for anime. One is made after another: for each picture of the film the one in between, and then
/// both of them larger. The film's next picture is only taken once all of that is there, and is left out where that is too late. So those in between are the
/// first to go, and they stay away: seeing them come and go is worse than not having them.
#[derive(Clone, Copy, Debug, Default)]
pub struct Between { /// For how many looks in a row, and in all.
    much: i32, well: i32 }
impl Between {
    /// What one takes next to the network, while nobody knows.
    const GUESS: f64 = 0.5;
    const NEVER: f64 = 1.4;
    /// How much of that time they may take. What has to stay free are the milliseconds by which a picture is late now and then, and those don't grow with the
    /// time that a picture has.
    pub fn most(length: f64) -> f64 { if length > 0.0 { (1.0 - 8.0 / length).clamp(0.5, 0.85) } else { 0.5 } }
    /// How much of the time from one picture of the film to the next that is, in milliseconds all three. What counts is when a picture is back, with all of
    /// the waiting, and 0 is for one in between that was never made.
    pub fn used(network: f64, between: f64, length: f64) -> f64 { if length > 0.0 {
        (2.0 * network + if between > 0.0 { between } else { Between::GUESS * network }) / length } else { 0.0 } }
    pub fn is_hopeless(network: f64, length: f64) -> bool { Between::used(network, 0.0, length) > Between::NEVER }
    /// Whether they go. Asked once a second while the film plays at its own speed or slower, with how many of its pictures were left out since. Slower play
    /// leaves more time, so going well then says nothing about normal speed.
    pub fn goes(&mut self, usage: f64, most: f64, left: i32, is_hot: bool, is_slower: bool) -> bool {
        if usage <= most && !is_hot { self.much = 0; self.well += !is_slower as i32; return false }
        // One look is enough where it is plain. A film that has just begun takes a little longer at first, which costs nothing while hardly anything is left
        // out. And what went well for a while may only be held up by something else.
        self.much += 1;
        self.much >= if is_hot { 2 } else if self.well >= 5 { 4 } else if usage > 1.0 || left > 1 { 1 } else if usage > 0.9 { 2 } else { 4 }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sizes_rates_and_memory() {
        assert!(is_ultra_hd(3840, 1600) && is_ultra_hd(2880, 2160) && !is_ultra_hd(1920, 1080) && !is_ultra_hd(2560, 1440));
        assert!(pace(23.976, 59.94) == 59.94 && pace(24.0, 0.0) == 24.0 && pace(30.0, 1000.0) == 30.0);
        // How much of a film is kept in memory follows what the computer can spare.
        assert_eq!(buffer(0.0), Buffer { ahead: 96, back: 32 }); // not known
        assert_eq!(buffer(700.0).ahead, 96);
        assert_eq!(buffer(2400.0), Buffer { ahead: 300, back: 100 });
        assert_eq!(buffer(9000.0), Buffer { ahead: 384, back: 128 });
    }

    #[test]
    fn how_far_ahead_a_film_is_loaded() {
        for (speed, megabits, is_dear, seconds) in [(1.0, 8.0, false, 60.0), (2.0, 8.0, false, 120.0) /* gone in a minute at that speed */,
            (1.0, 30.0, false, 40.0), (1.0, 90.0, false, 30.0) /* a third of a gigabyte */,
            (2.0, 100.0, false, 30.0) /* not 750 megabytes */, (2.0, 50.0, false, 60.0), (1.0, 8.0, true, 30.0), (0.5, 0.0, false, 30.0)] {
                assert_eq!(loads_ahead(speed, megabits, is_dear), seconds, "{speed} {megabits}") }
    }

    #[test]
    fn light_and_what_a_film_is() {
        for (mastering, content, nits, is_declared) in [(1000.0, 690.0, 1000.0, true), (600.0, 400.0, 600.0, true), (4000.0, 0.0, 4000.0, true),
            (4000.0, 600.0, 1000.0, true), (4000.0, 2500.0, 2500.0, true),
            (1000.0, 3000.0, 1000.0, true), (0.0, 0.0, 1000.0, false), (10000.0, 0.0, 1000.0, false) /* nothing declared */, (10000.0, 1800.0, 1800.0, true),
                (0.0, 400.0, 1000.0, true)] {
            assert_eq!(light(mastering, content), Told { nits, is_declared }, "{mastering} {content}");
        }
        assert_eq!(source_hdr(Transfer::Pq, 5, true, true), SourceHdr::DolbyVision);
        assert_eq!(source_hdr(Transfer::Pq, 0, true, true), SourceHdr::Plus);
        assert_eq!(source_hdr(Transfer::Pq, 0, false, true), SourceHdr::Hdr10);
        assert_eq!(source_hdr(Transfer::Pq, 0, false, false), SourceHdr::Pq);
        assert_eq!(source_hdr(Transfer::Hlg, 0, false, false), SourceHdr::Hlg);
        assert_eq!(source_hdr(Transfer::Bt709, 0, false, false), SourceHdr::None);
    }

    #[test]
    fn a_lighter_set_where_it_is_too_much() {
        let (mut adaptive, mut level) = (Adaptive::default(), 3);
        for _ in 0..3 { level = adaptive.choose(level, 3, 1.2, 2, false) }
        assert_eq!(level, 2);
        for _ in 0..38 { level = adaptive.choose(level, 3, 0.28, 0, false) }
        assert_eq!(level, 3);
        for _ in 0..2 { level = adaptive.choose(level, 3, 0.3, 0, true) }
        assert_eq!(level, 2);
        // The networks need 32.9 of 33.3 ms. That is fine while pictures wait and none is late, and no time to spare for a heavier set either.
        let after = |chip: f64, network: f64, waiting, late, looks| {
            let (mut one, mut set) = (Adaptive::default(), 2);
            for _ in 0..looks { set = one.choose(set, 3, Adaptive::used(chip / 33.3, network * 0.95 / 33.3, waiting, late), 0, false) }
            set
        };
        assert!(after(3.8, 32.9, 4, 0, 10) == 2 && after(3.8, 32.9, 2, 0, 60) == 2 && after(3.8, 40.0, 4, 0, 60) == 2);
        assert!(after(3.8, 32.9, 0, 0, 10) == 1 && after(3.8, 32.9, 1, 0, 10) == 1 && after(3.8, 32.9, 4, 1, 10) == 1);
        // Drawing counts as before, and so do networks with time to spare.
        assert!(after(32.0, 20.0, 4, 0, 10) == 1 && after(3.8, 10.0, 4, 0, 31) == 3);
    }

    #[test]
    fn pictures_in_between_go_first() {
        // How long the network takes by itself and with them, how long one in between takes, and the time from one picture of the film to the next. After how
        // many seconds they go, -1 for never begun and 0 for never, and which of the sets is used then.
        let both = |alone: f64, busy: f64, between: f64, length: f64, left: i32| {
            let (mut rule, mut sets, mut after, mut set) = (Between::default(), Adaptive::default(), if Between::is_hopeless(alone, length) { -1 } else { 0 },
                2);
            for second in 1..=60 {
                let fills = after == 0;
                let all = Between::used(busy, between, length);
                if fills && rule.goes(all, Between::most(length), left, false, false) { after = second }
                // As long as they are too much, nothing is taken from the network for it.
                if fills && all > Between::most(length) { continue }
                let usage = if fills { (busy + between / 2.0) * 2.0 / length } else { alone / length };
                set = sets.choose(set, 2, Adaptive::used(0.2, usage * 0.95, if fills { 2 } else { 4 }, 0), 0, false);
            }
            (after, set)
        };
        let usual = 1000.0 / 24.0;
        for (alone, busy, between, length, left, after) in [(26.8, 22.5, 11.5, usual, 0, -1), (24.4, 18.0, 17.0, usual, 0, -1), (17.9, 15.5, 9.0, usual, 0, 2),
            (17.9, 15.5, 9.0, usual, 4, 1), (23.0, 22.0, 11.0, usual, 0, 1),
            (17.0, 15.0, 8.3, 1000.0 / 30.0, 0, 1), (14.0, 11.5, 6.0, usual, 0, 0), (8.5, 7.5, 4.2, 1000.0 / 30.0, 0, 0),
                (34.0, 23.0, 17.5, 1000.0 / 12.0, 0, 0), (17.5, 14.5, 8.5, 1000.0 / 18.0, 0, 0)] {
            assert_eq!(both(alone, busy, between, length, left), (after, 2), "{alone} {length}");
        }
        for (fps, rate, between, both, wanted) in [(24.0, 1.0, false, false, usual), (24.0, 2.0, true, true, usual / 4.0),
            (24.0, 0.0, true, true, usual / 2.0), (24.0, 0.5, true, false, usual / 2.0), (24.0, 0.5, true, true, usual),
            (0.0, 1.0, false, false, usual)] { assert!((time_for(fps, rate, between, both) - wanted).abs() < 1e-9) }
        let slower = |rate: f64| {
            let (mut rule, mut sets, mut set, mut fills) = (Between::default(), Adaptive::default(), 2, true);
            for _ in 0..60 {
                let (all, most) = (Between::used(24.0, 19.0, usual / rate), Between::most(usual / rate));
                if fills && rule.goes(all, most, 0, false, false) { fills = false }
                if fills && all > most { continue }
                set = sets.choose(set, 2, Adaptive::used(0.2, (if fills { 24.0 + 19.0 / 2.0 } else { 24.0 }) * 0.95 / time_for(24.0, rate, fills, fills), 2,
                    1), 0, false);
            }
            (fills, set)
        };
        assert!(slower(0.5) == (true, 2) && slower(0.25) == (true, 2) && slower(1.0) == (false, 2));
        // A little too much as the film begins, with nothing left out, may still come right. It ends where it doesn't.
        let (mut begins, mut stays) = (Between::default(), Between::default());
        for _ in 0..3 { assert!(!begins.goes(0.85, 0.8, 0, false, false) && !stays.goes(0.85, 0.8, 1, false, false)) }
        assert!(!begins.goes(0.72, 0.8, 0, false, false) && !begins.goes(0.85, 0.8, 0, false, false) && stays.goes(0.85, 0.8, 0, false, false));
        // What went well isn't given up for three bad seconds, and heat takes it after two.
        let mut well = Between::default();
        for _ in 0..5 { assert!(!well.goes(0.6, 0.8, 0, false, false)) }
        for _ in 0..3 { assert!(!well.goes(3.0, 0.8, 20, false, false)) }
        assert!(!well.goes(0.6, 0.8, 0, false, false) && !well.goes(0.6, 0.8, 0, true, false) && well.goes(0.6, 0.8, 0, true, false));
        // Going well at half speed says nothing about normal speed, where they go at the first look. What already went well at normal speed still counts after
        // it.
        let (mut slow, mut known) = (Between::default(), Between::default());
        for _ in 0..6 { assert!(!known.goes(0.6, 0.8, 0, false, false)) }
        for _ in 0..60 { assert!(!slow.goes(0.75, 0.85, 0, false, true) && !known.goes(0.4, 0.85, 0, false, true)) }
        assert!(slow.goes(1.49, 0.8, 0, false, false) && !known.goes(1.49, 0.8, 0, false, false));
        // What has to stay free is about as long for every film, so a slow one may use more of its time.
        assert!(Between::most(1000.0 / 30.0) < 0.77 && (Between::most(usual) - 0.808).abs() < 0.001 && Between::most(1000.0 / 12.0) == 0.85
            && Between::most(1000.0 / 120.0) == 0.5);
    }
}
