//! Who reads a film, and who decodes its pictures and its sound. Each is a thread that sleeps until there is something to do, and goes with the film.

use std::collections::HashMap;
use std::sync::atomic::Ordering;
use std::sync::{Arc, Weak};
use std::time::Duration;

use pplay_decode::{Pictures, SoundWish, Sounds};
use pplay_film::{About, Film, Source, Step};
use pplay_reel::ff::{Kind, Stream};
use pplay_reel::{Block, Fault, Frame, Lane, Packet, Seconds, Serial, held};
use pplay_show::Feed;
use pplay_sound::bursts::{Bits, Packer};
use pplay_sound::{Ear, LOCK};

use crate::core::{Core, Event, Goal, Route, Run, when_there};
use crate::tray::{Heard, Out, Tray};

/// So many damaged pieces in a row, and it isn't damage.
const MOST_DAMAGED: u32 = 200;
/// A decoder whose pictures come so much after their time leaves out what no other picture needs, and one that is so far behind goes on from the last picture that
/// stands by itself. It is back in time when pictures come so long before they are due.
const LATE: Seconds = 0.15;
const FAR: Seconds = 0.8;
const EARLY: Seconds = 0.05;
/// So many pieces of sound may lie before the first picture of a jump.
const MOST_EARLY: usize = 256;

pub(crate) fn start(core: &Arc<Core>, run: &Arc<Run>, source: Source) {
    let (weak, theirs) = (Arc::downgrade(core), run.clone());
    spawn("film", move || read(&weak, &theirs, &source));
}
fn spawn(name: &str, work: impl FnOnce() + Send + 'static) {
    if let Err(error) = std::thread::Builder::new().name(name.into()).spawn(work) { log::error!("no thread for {name}: {error}") }
}

/// Whether the file has all its streams beside each other, so that reading one brings the others anyway.
fn lies_together(container: &str) -> bool { ["matroska", "mpeg", "avi", "asf", "ogg", "flv"].iter().any(|one| container.contains(one)) }

/// The clock of what is heard, as the pictures go by it.
struct Heeds(pplay_sound::Clock);
impl pplay_show::pace::Clock for Heeds {
    fn read(&self) -> pplay_show::pace::Reading {
        let now = self.0.read();
        pplay_show::pace::Reading { at: now.at, when: now.when, speed: now.speed, moves: now.moves, serial: now.serial }
    }
    fn lock_to(&self, factor: f64) -> bool { const { assert!(LOCK > 0.001) }; self.0.lock_to(factor) }
}

// Reading

fn read(core: &Weak<Core>, run: &Arc<Run>, source: &Source) {
    let mut film = match Film::open_on(&run.link, source, &run.stop) {
        Ok(film) => film,
        Err(Fault::Stopped) => return,
        Err(fault) => { when_there(core, |core| core.tell(run, Event::Failed(fault))); return }
    };
    let about = Arc::new(film.about().clone());
    let Some(picture) = about.picture else {
        when_there(core, |core| core.tell(run, Event::Failed(Fault::Unreadable("there are no pictures in it".into()))));
        return
    };
    let of = |kind: Kind| about.streams.iter().filter(|one| one.kind == kind).map(|one| one.index).collect::<Vec<_>>();
    let (sounds, words) = (of(Kind::Sound), of(Kind::Words));
    let layer = about.streams.iter().find(|one| one.second_layer_of == Some(picture)).cloned();
    let layer = layer.filter(|_| held(&run.wish).adds_layer);
    let tray = run.tray.get_or_init(|| Tray::new(&run.stop, &sounds)).clone();
    // Sound that is through waits for the net together with the pictures, and for nothing else.
    run.speaker.when_dry({ let tray = tray.clone(); move || !tray.is_dry() });
    run.reads_all.store(about.is_live || lies_together(&about.container), Ordering::Release);
    let _ = run.about.set(about.clone());
    if run.stop.is_on() { return }
    if sounds.is_empty() { run.speaker.set_has_sound(false) }
    when_there(core, |core| { core.words.set_film(&about.streams, about.fonts.iter().map(font).collect()); core.tell(run, Event::Opened(about.clone())) });
    // Where each sound lies somewhere else, only the one that is heard is read.
    if !run.reads_all.load(Ordering::Acquire) && !sounds.is_empty() { tray.wait_for_choice(Duration::from_secs(1)) }

    let choose = |film: &mut Film| {
        let mut wanted = vec![picture];
        wanted.extend(layer.as_ref().map(|one| one.index));
        wanted.extend(&words);
        match tray.heard() { Heard::Stream(stream) if !run.reads_all.load(Ordering::Acquire) => wanted.push(stream), _ => if run.reads_all.load(Ordering::Acquire) { wanted.extend(&sounds) } }
        film.choose(&wanted);
    };
    // Whoever chooses a sound looks at this after saying which.
    run.is_reading.store(true, Ordering::SeqCst);
    choose(&mut film);

    // More pictures than that only take room on the graphics card, where one in 4K has 12 to 24 MB.
    let frames = Lane::of(&run.stop, if about.film.is_large() { 3 } else { 5 });
    let _ = run.frames.set(frames.clone());
    let stream = about.streams[picture].clone();
    {
        let mut wish = held(&run.wish);
        wish.layer = layer.clone();
        wish.holds = (if about.film.is_large() { 3 } else { 5 } + pplay_show::HOLDS + 1) as u32;
    }
    let Some(feed) = when_there(core, |core| { let mut feed = None; core.with_show(|show| feed = Some(show.feed(&frames))); feed }).flatten() else { return };
    spawn("pictures", { let (core, run, tray) = (core.clone(), run.clone(), tray.clone()); move || pictures(&core, &run, &tray, &stream, &feed) });

    when_there(core, |core| {
        let mut inside = held(&run.inside);
        inside.state.is_open = true;
        if (inside.place - source.near).abs() > 0.01 { let to = inside.place; core.jump(run, &mut inside, to, 0.0) } else {
            let serial = run.stop.serial();
            run.speaker.jump(Some(source.near), serial);
            tray.begin(serial, source.near);
        }
        drop(inside);
        release(core, run);
    });

    let (mut landing, mut troubles) = (None::<Goal>, 0u32);
    // Came with a jump, before the first picture said where that lands.
    let mut early = Vec::<Packet>::new();
    let mut is_picture = vec![false; about.streams.len()];
    is_picture[picture] = true;
    if let Some(layer) = &layer { is_picture[layer.index] = true }
    while !run.stop.is_on() {
        if run.chosen.swap(false, Ordering::AcqRel) { choose(&mut film) }
        let goal = held(&run.inside).goal.take();
        if let Some(goal) = goal {
            match film.jump(goal.to, true) {
                Ok(serial) if serial == goal.serial => { early.clear(); landing = Some(goal); troubles = 0 }
                // Somebody wants to be elsewhere by now.
                Ok(_) | Err(Fault::Stopped) => continue,
                Err(fault) => {
                    held(&run.inside).goal.get_or_insert(goal);
                    trouble(core, run, &tray, fault, &mut troubles);
                    continue;
                }
            }
        }
        let packet = match film.next() {
            Ok(Step::Packet(packet)) => packet,
            Ok(Step::Waits) | Err(Fault::Stopped) => continue,
            Ok(Step::Fonts(fonts)) => { when_there(core, |core| core.words.add_fonts(fonts.iter().map(font).collect())); continue }
            Ok(Step::End) => {
                let serial = run.stop.serial();
                if held(&run.inside).goal.is_some() { continue }
                // Nothing came after the place that somebody went to.
                if let Some(goal) = landing.take() { land(run, &tray, goal, goal.to) }
                tray.end(serial);
                when_there(core, |core| core.may_flow(run, &tray));
                tray.rest(serial, None);
                continue;
            }
            Err(fault) => { trouble(core, run, &tray, fault, &mut troubles); continue }
        };
        troubles = 0;
        let (stream, serial) = (packet.stream, packet.serial);
        if let Some(goal) = landing.take() {
            if serial != goal.serial { early.clear(); continue }
            if !is_picture[stream] && goal.before > 0.0 && early.len() < MOST_EARLY { early.push(packet); landing = Some(goal); continue }
            let is_near = is_picture[stream] && packet.at < goal.to && goal.to - packet.at <= goal.before;
            land(run, &tray, goal, if is_near { packet.at } else { goal.to });
        }
        for packet in early.drain(..).chain([packet]) { if pass_on(core, run, &tray, &about, packet, &is_picture).is_err() { return } }
    }
}
fn pass_on(core: &Weak<Core>, run: &Run, tray: &Tray, about: &About, packet: Packet, is_picture: &[bool]) -> Result<(), Fault> {
    let (stream, serial) = (packet.stream, packet.serial);
    if about.streams[stream].kind == Kind::Words { when_there(core, |core| core.words.give(&packet)); return Ok(()) }
    // The film stands still until there is enough to go on with. Nobody takes anything meanwhile, so nobody would say when that is.
    let is_dry = || when_there(core, |core| core.is_dry(run)).unwrap_or(false);
    while is_dry() && tray.is_full() && run.stop.serial() == serial && !run.stop.is_on() {
        when_there(core, |core| core.may_flow(run, tray));
        if is_dry() { tray.rest(serial, Some(Duration::from_millis(50))) }
    }
    tray.give(packet, !is_picture[stream])?;
    when_there(core, |core| core.may_flow(run, tray));
    Ok(())
}
fn font(one: &pplay_film::Font) -> pplay_words::Font { pplay_words::Font { name: one.name.clone(), data: one.data.clone() } }

/// The film goes on from there.
fn land(run: &Run, tray: &Tray, goal: Goal, at: Seconds) {
    if at != goal.to { run.speaker.jump(Some(at), goal.serial) }
    tray.begin(goal.serial, at);
}

/// The reader has asked again and again by itself already. So this goes on a little slower, until the app has had enough, or has a new address.
fn trouble(core: &Weak<Core>, run: &Run, tray: &Tray, fault: Fault, count: &mut u32) {
    log::info!("reading the film: {fault}");
    if *count == 0 || *count % 10 == 0 { when_there(core, |core| core.tell(run, Event::Trouble(fault))); }
    *count += 1;
    tray.rest(run.stop.serial(), Some(Duration::from_millis((250 * u64::from(*count)).min(2000))));
}

/// Somebody is there to see it, so it is shown and heard from now on.
pub(crate) fn release(core: &Core, run: &Arc<Run>) {
    let (Some(frames), Some(about), Some(tray)) = (run.frames.get(), run.about.get(), run.tray.get()) else { return };
    {
        let mut inside = held(&run.inside);
        if inside.state.is_held || !inside.state.is_open || std::mem::replace(&mut inside.is_shown, true) { return }
        let words = core.words.clone();
        let film = pplay_show::Film {
            pictures: frames.clone(), stop: run.stop.clone(), clock: Box::new(Heeds(run.clock.clone())), words: Some(Box::new(move |at| words.at(at))),
            length: if about.fps > 0.0 { 1.0 / about.fps } else { 0.0 },
        };
        core.with_show(|show| { show.play(inside.state.plays); show.set_film(Some(film)) });
        core.settle(run, &mut inside);
    }
    let weak = held(&run.me).clone();
    let (run, tray, about) = (run.clone(), tray.clone(), about.clone());
    spawn("sounds", move || sounds(&weak, &run, &tray, &about));
}

// Pictures

fn pictures(core: &Weak<Core>, run: &Run, tray: &Tray, stream: &Stream, feed: &Feed) {
    if let Err(fault) = make_pictures(core, run, tray, stream, feed) && fault != Fault::Stopped {
        log::warn!("no pictures: {fault}");
        when_there(core, |core| core.tell(run, Event::NoPicture(fault)));
    }
}
fn make_pictures(core: &Weak<Core>, run: &Run, tray: &Tray, stream: &Stream, feed: &Feed) -> Result<(), Fault> {
    let (mut decoder, mut turn, mut damaged, mut serial) = (None::<Pictures>, 0, 0, 0);
    let (mut hurries, mut came) = (false, None);
    loop {
        let next = tray.picture()?;
        let (packet, is_end) = match next {
            Out::Goal(goal) => {
                serial = goal.serial;
                let now = run.card_turn.load(Ordering::Acquire);
                let card = held(&run.card).clone();
                let decoder = match &mut decoder {
                    Some(decoder) => { decoder.clear(); if now != turn { decoder.set_card(card.as_ref())? } decoder }
                    none => none.insert(Pictures::open(stream, card.as_ref(), held(&run.wish).clone())?),
                };
                turn = now;
                decoder.skip_until(Some(goal.at));
                came = None;
                tell_way(core, run, decoder);
                continue;
            }
            Out::Packet(packet) => (Some(packet), false),
            Out::End => (None, true),
        };
        let Some(decoder) = &mut decoder else { continue };
        match give_and_take(decoder, packet, &mut |frame| { came = Some(frame.at); feed.give(Arc::new(frame)) }) {
            Ok(()) => damaged = 0,
            Err(Fault::Stopped) => return Err(Fault::Stopped),
            Err(fault) => {
                damaged += 1;
                if damaged == 1 { log::info!("a picture is damaged: {fault}") }
                if damaged > MOST_DAMAGED { return Err(fault) }
            }
        }
        if let Some(news) = decoder.news() { tell_way(core, run, decoder); when_there(core, |core| core.tell(run, Event::Decodes(news))); }
        if is_end { feed.end(serial) }
        // The sound goes on, whatever happens here.
        let now = run.clock.read();
        let Some(late) = came.filter(|_| now.moves && now.serial == serial && !is_end).map(|at| now.at - at) else { continue };
        if late > FAR && let Some(at) = tray.leap(now.at) {
            log::debug!("the decoder is {late:.1} s behind and goes on at {at:.1}");
            decoder.clear();
            decoder.skip_until(Some(at));
            came = None;
        }
        let should = if hurries { late > -EARLY } else { late > LATE };
        if should != hurries { hurries = should; decoder.hurry(hurries) }
    }
}
fn give_and_take(decoder: &mut Pictures, packet: Option<Packet>, to: &mut dyn FnMut(Frame) -> Result<(), Fault>) -> Result<(), Fault> {
    let given = decoder.give(packet);
    while let Some(frame) = decoder.take()? { to(frame)? }
    given
}
fn tell_way(core: &Weak<Core>, run: &Run, decoder: &Pictures) {
    run.adds_layer.store(decoder.adds_layer(), Ordering::Relaxed);
    let way = Some(decoder.way());
    if std::mem::replace(&mut *held(&run.way), way) != way { when_there(core, |_| log::info!("pictures are decoded by {:?}", decoder.way())); }
}

// Sound

enum Maker { Sounds(Box<Sounds>), Packer(Packer) }

fn sounds(core: &Weak<Core>, run: &Run, tray: &Tray, about: &About) {
    let (mut maker, mut made_of) = (None::<Maker>, None::<(usize, Option<Bits>)>);
    let (mut serial, mut ear, mut heights): (Serial, Option<Ear>, HashMap<usize, bool>) = (0, None, HashMap::new());
    let mut stream = 0;
    while let Ok(next) = tray.sound() {
        let (packet, is_end) = match next {
            Out::Goal(goal) => {
                (serial, stream) = (goal.serial, goal.stream);
                let Some(own) = about.streams.get(stream) else { continue };
                let bits = if *held(&run.route) == Route::Bits { held(&run.simpler).or_else(|| Bits::of(&own.setup)) } else { None };
                if goal.is_alone {
                    while let Ok(pplay_reel::Taken::Item(_)) = run.blocks.try_take() {}
                }
                if made_of != Some((stream, bits)) {
                    made_of = Some((stream, bits));
                    maker = match bits {
                        Some(bits) => Some(Maker::Packer(Packer::new(bits))),
                        None => match Sounds::open(own, SoundWish { height: run.height }) {
                            Ok(sounds) => Some(Maker::Sounds(Box::new(sounds))),
                            Err(fault) => {
                                log::warn!("no sound: {fault}");
                                when_there(core, |core| core.tell(run, Event::NoSound(fault)));
                                None
                            }
                        },
                    };
                    run.speaker.set_bits(bits.filter(|_| maker.is_some()));
                    // The film goes on without it.
                    run.speaker.set_has_sound(maker.is_some());
                }
                if goal.is_alone { run.speaker.jump(Some(goal.at), serial) }
                match &mut maker {
                    Some(Maker::Sounds(sounds)) => { sounds.clear(); sounds.skip_until(Some(goal.at)) }
                    Some(Maker::Packer(packer)) => packer.clear(),
                    None => {}
                }
                continue;
            }
            Out::Packet(packet) => (Some(packet), false),
            Out::End => (None, true),
        };
        let mut give = |block: Block| {
            if run.ear.is_on() {
                if !ear.as_ref().is_some_and(|ear| ear.fits(&block)) { ear = Some(Ear::of(&block)) }
                if let Some(ear) = &mut ear { ear.take(&block, &run.ear.memory) }
            }
            // It would wait for room that only comes once the speaker heard of the other one.
            if tray.has_sound_goal() { Err(Fault::Other(String::new())) } else { run.blocks.give(serial, block) }
        };
        match &mut maker {
            Some(Maker::Sounds(sounds)) => {
                if let Err(fault) = sounds.give(packet) { log::debug!("sound is damaged: {fault}") }
                loop {
                    match sounds.take() {
                        Ok(Some(block)) => if give(block).is_err() { break },
                        Ok(None) => break,
                        Err(fault) => { log::debug!("sound is damaged: {fault}"); break }
                    }
                }
                let has = sounds.has_height();
                if heights.get(&stream) != Some(&has) {
                    heights.insert(stream, has);
                    *held(&run.heights) = heights.clone();
                    when_there(core, |core| core.tell(run, Event::Height { stream, has }));
                }
            }
            Some(Maker::Packer(packer)) => if let Some(packet) = packet && let Some(block) = packer.give(&packet) { let _ = give(block); },
            None => {}
        }
        if is_end { run.blocks.end(serial) }
    }
}
