//! Asks a server for a film, part by part. Some requests hang, and the same one is answered at once on another connection. So one that stays silent gets others
//! beside it, and the first to bring something goes on alone. What fails is asked for again, for as long as the film is open: the network can be gone for a
//! while, and a film that has come this far plays on meanwhile.

use std::collections::BTreeMap;
use std::future::{Future, poll_fn};
use std::pin::{Pin, pin};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, Weak};
use std::task::Poll;
use std::time::{Duration, Instant};

use pplay_base::net::{Ask, Bytes, Line, NetError, Stream, Url};
use pplay_reel::{Fault, Seconds, held};
use tokio::sync::Notify;
use tokio::time::sleep;

use crate::Source;
use crate::store::Store;
use crate::times::Times;

/// How long a link may stay silent before the film can't be opened. PPlay's own torrent server gets more: it is silent until somebody sends the piece.
const LIMIT: Duration = Duration::from_secs(15);
const LIMIT_HERE: Duration = Duration::from_secs(90);

/// How the connection to a film is, and what can be done about it. Any thread may have one.
#[derive(Clone)]
pub struct Link(pub(crate) Arc<Inner>);

pub(crate) struct Inner {
    state: Mutex<State>,
    /// There is a new address. Whoever waits asks there at once.
    renewed: Notify,
    /// PPlay's own torrent server. It says nothing until somebody sends the piece, and hangs up when it can't go on.
    pub is_here: bool,
    is_file: bool,
    trusts: bool,
    near: Seconds,
    waits: AtomicBool,
    store: Mutex<Weak<Store>>,
    pub times: Mutex<Times>,
    /// This is one piece of a list, which that is the link of. Whoever asks how it goes asks there.
    list: Option<Arc<Inner>>,
    /// For a list: when the pieces end that are here or on their way, in order from the one that is read now.
    pub pieces: Mutex<Vec<(Seconds, Weak<Store>)>>,
}

struct State {
    url: Option<Url>,
    headers: Arc<Vec<(String, String)>>,
    /// Where the film really is. Debrid links redirect: the final address is used again, and the first one if that expires.
    direct: Option<Url>,
    /// The address before the last one, until that has shown that it leads to the same file.
    before: Option<(Option<Url>, Arc<Vec<(String, String)>>)>,
    /// Counts the addresses.
    turn: u32,
    /// For what is asked next.
    line: Option<Line>,
    length: Option<u64>,
    began: Instant,
    /// When something last came, and when it last gave up.
    heard: Option<Instant>, lost: Option<Instant>,
    /// How many requests hung, so that another one brought it, and how many were sent once more.
    passed: u32, again: u32,
    answer: Option<Duration>,
    /// How long an answer takes where the film is, going by the last ones, or 0.
    usual: f64,
    /// Grows when asking twice turned out to be for nothing.
    slack: f64,
    is_crowded: bool,
    fault: Option<Fault>,
    /// Why a reader got nothing, until somebody has heard of it.
    failed: Option<Fault>,
    /// Until when the film may take to open.
    limit: Option<Instant>,
    /// How many wait for something, since when, and the longest that nothing came meanwhile.
    readers: u32, since: Instant, longest: Duration,
    /// What came in each of the last seconds, and the newest of them.
    bytes: [u64; 30], second: u64,
    /// How far requests had come that ended without an answer, or with a refusal.
    ends: BTreeMap<String, u32>,
    ahead: Ahead,
}

/// How much of the film to have at hand.
#[derive(Clone, Copy)]
struct Ahead { seconds: Option<Seconds>, most: u64, megabits: f64 }

/// These belong to the connection, or would change which bytes come back.
fn may_be_sent(name: &str) -> bool {
    !["range", "host", "connection", "content-length", "accept-encoding", "if-range"].contains(&name.to_ascii_lowercase().as_str())
}

fn is_secret(name: &str) -> bool { ["authorization", "cookie", "proxy-authorization"].contains(&name.to_ascii_lowercase().as_str()) }

impl Link {
    /// Nothing is asked yet. Whoever wants to know how it goes while a film is opened makes this first, and gives it to [`crate::Film::open_on`].
    pub fn new(source: &Source) -> Link {
        let url = Url::parse(&source.url).ok().filter(|url| matches!(url.scheme(), "http" | "https"));
        let is_here = url.as_ref().and_then(Url::host_str) == Some("127.0.0.1");
        let is_file = !source.url.contains("://") || source.url.starts_with("file://");
        let now = Instant::now();
        Link(Arc::new(Inner {
            renewed: Notify::new(), is_here, is_file, trusts: source.trusts, near: source.near, waits: AtomicBool::new(false), store: Mutex::default(),
                times: Mutex::default(), list: None,
            pieces: Mutex::default(),
            state: Mutex::new(State {
                url, headers: Arc::new(source.headers.iter().filter(|(name, _)| may_be_sent(name)).cloned().collect()), direct: None, before: None, turn: 0,
                    line: None, length: None, began: now,
                heard: None, lost: None, passed: 0, again: 0, answer: None, usual: 0.0, slack: 1.0, is_crowded: false, fault: None, failed: None, limit: None,
                    readers: 0, since: now,
                longest: Duration::ZERO, bytes: [0; 30], second: 0, ends: BTreeMap::new(), ahead: Ahead { seconds: None, most: 256 << 20, megabits: 0.0 },
            }),
        }))
    }

    /// The same film at another address, for when this one says nothing any more. If it leads to a file of another length, it isn't used.
    pub fn renew(&self, source: &Source) {
        let Some(url) = Url::parse(&source.url).ok().filter(|url| matches!(url.scheme(), "http" | "https")) else { return };
        if self.0.is_file || self.0.is_here { return }
        {
            let mut state = held(&self.0.state);
            if state.before.is_none() { state.before = Some((state.url.clone(), state.headers.clone())) }
            state.url = Some(url);
            state.headers = Arc::new(source.headers.iter().filter(|(name, _)| may_be_sent(name)).cloned().collect());
            state.direct = None;
            state.turn += 1;
            // What the old one refused says nothing about this one.
            state.lost = None;
            // The new one gets nearly as long as the first had.
            if state.limit.is_some() { state.limit = Some(Instant::now() + LIMIT * 2 / 3) }
        }
        self.0.renewed.notify_waiters();
    }

    /// Some of the film came in during the last seconds.
    pub fn arriving(&self) -> bool { self.0.is_file || held(&self.0.state).heard.is_some_and(|heard| heard.elapsed() < Duration::from_secs(5)) }
    /// Somebody waits for an answer, or for the rest of one.
    pub fn asking(&self) -> bool {
        let is_waited_for = held(&self.0.state).readers > 0;
        is_waited_for || !self.0.is_file && self.0.store().is_some_and(|store| store.is_busy())
    }
    /// For how long nothing has come in, while somebody waits for it.
    pub fn silent_for(&self) -> Duration {
        let state = held(&self.0.state);
        if state.readers > 0 { state.heard.unwrap_or(state.since).max(state.since).elapsed() } else { Duration::ZERO }
    }
    /// The connection failed, and nothing has come in since. It goes on trying, and a new address may help.
    pub fn cut_off(&self) -> bool { let state = held(&self.0.state); state.lost.is_some() && state.lost > state.heard }
    /// How many requests got no answer, so that another one brought it.
    pub fn hung(&self) -> u32 { held(&self.0.state).passed }
    /// How long the first answer took.
    pub fn answer(&self) -> Option<Duration> { held(&self.0.state).answer }
    /// Something came in at all.
    pub fn has_answered(&self) -> bool { self.0.is_file || held(&self.0.state).heard.is_some() }
    /// What gets no answer is asked again. Not by PPlay's own torrent server, which takes its time.
    pub fn repeats(&self) -> bool { !self.0.is_file && !self.0.is_here }
    /// The network failed or was slow, so trying again may help.
    pub fn interrupted(&self) -> bool { held(&self.0.state).fault.is_some() }
    /// What went wrong last, if anything has.
    pub fn fault(&self) -> Option<Fault> { held(&self.0.state).fault.clone() }
    /// The address where the film really is, once it is known, for whoever reads it beside this.
    pub fn place(&self) -> Option<String> { let state = held(&self.0.state); state.direct.as_ref().or(state.url.as_ref()).map(|url| url.to_string()) }

    /// How much of the film is here beyond a moment of it. What is on its way to the decoders comes before that, and counts as well.
    pub fn buffered(&self, at: Seconds) -> Seconds {
        {
            let pieces = held(&self.0.pieces);
            if !pieces.is_empty() {
                let whole = pieces.iter().take_while(|(_, store)| store.upgrade().is_none_or(|store| !store.is_busy())).last();
                return whole.map_or(0.0, |(end, _)| (end - at).max(0.0));
            }
        }
        let Some(store) = self.0.store() else { return 0.0 };
        let (_, edge, length) = store.reach();
        (held(&self.0.times).at(edge, length) - at).max(0.0)
    }
    /// The bytes that are held in memory.
    pub fn held(&self) -> u64 {
        let pieces: Vec<_> = held(&self.0.pieces).iter().filter_map(|(_, store)| store.upgrade()).collect();
        pieces.iter().map(|store| store.held()).sum::<u64>() + self.0.store().map_or(0, |store| store.held())
    }
    /// How much of the film to have at hand, so that it plays on while a server hangs, and the most that may take in memory. See [`crate::policy::loads_ahead`]
    /// and [`crate::policy::buffer`].
    pub fn load_ahead(&self, seconds: Seconds, most: u64) {
        {
            let mut state = held(&self.0.state);
            (state.ahead.seconds, state.ahead.most) = (Some(seconds), most);
        }
        if let Some(store) = self.0.store() && store.is_open() { let (ahead, behind) = self.0.goal(); store.goes_on(ahead, behind) }
    }

    /// What came in lately, and what had to be waited for since this was last asked. For the log, so without any address.
    pub fn account(&self) -> String {
        let mut state = held(&self.0.state);
        let now = Instant::now();
        state.waited(now);
        state.turn_to(now);
        let all: u64 = state.bytes.iter().sum();
        let said = format!("{:.1} MB in the last 30 s, silent for up to {:.1} s, asked again {} times", all as f64 / 1e6, state.longest.as_secs_f64(),
            state.again);
        (state.longest, state.again, state.since) = (Duration::ZERO, 0, now);
        said
    }
    /// How far those requests had come that brought nothing. Sometimes no film at all comes in for minutes, and this shows whether that is the server, the
    /// connection or this app. For the log, so without any address.
    pub fn explain(&self) -> String {
        let state = held(&self.0.state);
        state.ends.iter().map(|(end, count)| format!("{count} {end}")).collect::<Vec<_>>().join(", ")
    }
}

impl State {
    fn turn_to(&mut self, now: Instant) {
        let second = now.duration_since(self.began).as_secs();
        if second >= self.second + 30 { self.bytes = [0; 30] } else { for one in self.second + 1..=second { self.bytes[(one % 30) as usize] = 0 } }
        self.second = self.second.max(second);
    }
    fn waited(&mut self, now: Instant) {
        if self.readers > 0 { self.longest = self.longest.max(now.duration_since(self.heard.unwrap_or(self.since).max(self.since))) }
    }
}

impl Inner {
    /// For one piece of a list. It goes over the same connections.
    pub fn piece(self: &Arc<Self>, url: Url) -> Arc<Inner> {
        let link = Link::new(&Source { url: url.to_string(), trusts: self.trusts, near: 100.0, ..Source::default() });
        let mut one = Arc::into_inner(link.0).expect("nobody else has it yet");
        {
            let list = held(&self.state);
            let own = one.state.get_mut().unwrap_or_else(std::sync::PoisonError::into_inner);
            // Sign-in details stay with the site they were given for.
            let is_same = [&list.url, &list.direct].into_iter().flatten().any(|known| known.origin() == url.origin());
            own.headers = Arc::new(list.headers.iter().filter(|(name, _)| is_same || !is_secret(name)).cloned().collect());
            (own.line, own.slack, own.is_crowded) = (list.line.clone(), list.slack, list.is_crowded);
        }
        one.list = Some(self.clone());
        Arc::new(one)
    }
    /// Who is asked how it goes.
    fn root(&self) -> &Inner { self.list.as_deref().unwrap_or(self) }
    /// The film is still being opened.
    fn is_opening(&self) -> bool { held(&self.root().state).limit.is_some() }
    fn store(&self) -> Option<Arc<Store>> { held(&self.store).upgrade() }
    pub fn reads(&self, store: &Arc<Store>) { *held(&self.store) = Arc::downgrade(store) }
    /// The film is being opened from here on, and for no longer than is allowed without a word from the server.
    pub fn opens(&self) { held(&self.state).limit = Some(Instant::now() + if self.is_here { LIMIT_HERE } else { LIMIT }) }
    pub fn is_opened(&self) { let mut state = held(&self.state); (state.limit, state.fault) = (None, None) }
    /// It is played from its start, so that comes first and goes on.
    pub fn starts_here(&self) -> bool { self.near < 1.0 }
    /// What is far from having arrived is waited for as well, where a server only hands out all of a file.
    pub fn waits(&self) -> bool { self.root().waits.load(Ordering::Relaxed) }
    pub fn set_waits(&self, waits: bool) { self.waits.store(waits, Ordering::Relaxed) }
    pub fn is_crowded(&self) -> bool { held(&self.state).is_crowded }
    pub fn usual_answer(&self) -> f64 { let usual = held(&self.state).usual; if usual > 0.0 { usual } else { 0.3 } }
    pub fn fails(&self, fault: Fault) { let mut state = held(&self.root().state); (state.fault, state.failed) = (Some(fault.clone()), Some(fault)) }
    pub fn take_failed(&self) -> Option<Fault> { held(&self.state).failed.take() }
    /// How many bytes to have at hand, and how many of those that were played.
    pub fn goal(&self) -> (u64, u64) {
        let ahead = held(&self.state).ahead;
        // Of a torrent the server itself loads ahead, and a file is always here.
        if self.is_here { return (32 << 20, 32 << 20) }
        if self.is_file { return (16 << 20, 16 << 20) }
        let seconds = self.seconds_ahead();
        let bytes = if ahead.megabits > 0.0 { (seconds * ahead.megabits * 125_000.0) as u64 } else { 64 << 20 };
        let bytes = bytes.clamp(4 << 20, ahead.most.max(4 << 20));
        (bytes, (bytes / 3).max(4 << 20))
    }
    /// How many seconds to have at hand.
    pub fn seconds_ahead(&self) -> Seconds {
        let ahead = held(&self.state).ahead;
        ahead.seconds.unwrap_or_else(|| crate::policy::loads_ahead(1.0, ahead.megabits, false))
    }
    pub fn set_megabits(&self, megabits: f64) { held(&self.state).ahead.megabits = megabits }
    /// How long the reader may wait for the film to open. `None`: for ever.
    pub fn patience_left(&self, is_open: bool) -> Option<Duration> {
        if is_open { return None }
        let state = held(&self.root().state);
        let limit = state.limit?;
        // While something comes it goes on, however slowly.
        let limit = state.heard.map_or(limit, |heard| limit.max(heard + if self.is_here { LIMIT_HERE } else { LIMIT }));
        Some(limit.saturating_duration_since(Instant::now()))
    }
    /// Somebody waits for something, until that is dropped.
    pub fn enters(self: &Arc<Self>) -> Waiting {
        if let Some(list) = &self.list { return list.enters() }
        let mut state = held(&self.state);
        if state.readers == 0 { state.since = Instant::now() }
        state.readers += 1;
        Waiting(self.clone())
    }
    pub fn came(&self, bytes: usize) {
        if let Some(list) = &self.list { list.came(bytes) }
        let mut state = held(&self.state);
        let now = Instant::now();
        state.waited(now);
        state.heard = Some(now);
        state.turn_to(now);
        let second = (state.second % 30) as usize;
        state.bytes[second] += bytes as u64;
    }
    /// What is asked now: where, with what, on which line, and which of the addresses that is.
    fn next_ask(&self, goes_back: bool, is_fresh: bool) -> Result<(Url, Ask, Line, u32), NetError> {
        let mut state = held(&self.state);
        let first = state.url.clone().ok_or(NetError::BadUrl)?;
        let url = if goes_back { first.clone() } else { state.direct.clone().unwrap_or_else(|| first.clone()) };
        let line = match &state.line {
            Some(line) if !is_fresh => line.clone(),
            _ if !is_fresh && self.shares() => ready()?,
            _ => Line::new(self.trusts, self.is_here)?,
        };
        if !is_fresh { state.line = Some(line.clone()) }
        let mut ask = Ask::get(url.clone());
        // Sign-in details stay with the site they were given for.
        let is_same = url.origin() == first.origin();
        ask.headers = state.headers.iter().filter(|(name, _)| is_same || !is_secret(name)).cloned().collect();
        Ok((url, ask, line, state.turn))
    }
    fn shares(&self) -> bool { !self.trusts && !self.is_here }
    fn ended(&self, how: &str) { *held(&self.root().state).ends.entry(how.to_owned()).or_default() += 1 }
}

/// The connections that the last film used. Making a set takes ten milliseconds, and the next film is often on the same server, which then needs no handshake.
static LAST: Mutex<Option<Line>> = Mutex::new(None);
pub(crate) fn ready() -> Result<Line, NetError> {
    let mut last = held(&LAST);
    if let Some(line) = &*last { return Ok(line.clone()) }
    let line = Line::new(false, false)?;
    *last = Some(line.clone());
    Ok(line)
}

pub(crate) struct Waiting(Arc<Inner>);
impl Drop for Waiting {
    fn drop(&mut self) {
        let mut state = held(&self.0.state);
        state.waited(Instant::now());
        state.readers -= 1;
    }
}

// ---- One part of the film, from the first request for it to its last byte

/// What the requests of a job tell each other.
struct Note { status: Option<u16>, is_crowded: bool, heard: Instant }

/// How one request went until the first of its bytes.
enum First {
    Brings { stream: Stream, bytes: Bytes, /// Where the answer came from, if it is the right one.
        url: Url },
    Whole { stream: Stream, total: Option<u64> },
    /// It is at its end already.
    Nothing,
    Refuses { status: u16, pause: f64 },
    Fails(NetError),
    /// The new address leads somewhere else, and the one before counts again.
    Wrong,
}

struct Asking { future: Pin<Box<dyn Future<Output = First> + Send>>, line: Line, is_fresh: bool, turn: u32 }

enum Event { Piece(Result<Option<Bytes>, NetError>), First(usize, First), Time, Renewed }

/// How one try ended.
enum End { Done, Whole(Stream, Option<u64>), Refused(u16, f64), Silent, Broken(NetError), /// The address is another one now.
    Again }

const PATIENCE: Duration = Duration::from_secs(25);

/// Brings a stretch, whatever it takes. Ends when that is there, when nobody wants it any more, or when it can't be had while the film is opened.
pub(crate) async fn run(store: Arc<Store>, id: u32) {
    let link = store.link.clone();
    let began = Instant::now();
    // No longer than a film waits for its first picture.
    let (mut attempt, mut patience, mut misses) = (0, 12.0, 0u32);
    loop {
        let Some(wanted) = store.wanted(id) else { return };
        let before = wanted.from;
        let end = attempt_once(&store, id, &link).await;
        let after = store.wanted(id).map(|wanted| wanted.from);
        let Some(after) = after else { return };
        if after != before { (attempt, misses) = (0, 0) }
        let fault = match end {
            End::Done if store.length().is_none() || store.is_piece => return store.ends(id, None),
            End::Again => continue,
            End::Whole(stream, total) => {
                if !store.comes_whole(id, total) {
                    return store.ends(id, Some(Fault::Other("this server sends all of the film at once, and there is no room for it".into()))) }
                return flow(&store, id, &link, stream).await;
            }
            End::Refused(429 | 503, pause) if patience > 0.0 => {
                // Asking again at once would only make it take longer.
                let pause = f64::min(patience, if pause > 0.0 { pause } else { 2.0 });
                patience -= pause;
                rest(&link, pause).await;
                continue;
            }
            End::Refused(status, _) => Fault::Refused(status),
            End::Broken(NetError::Secure) => Fault::UnknownServer(held(&link.state).url.as_ref().and_then(Url::host_str).unwrap_or_default().to_owned()),
            End::Broken(NetError::Offline) => Fault::Offline,
            End::Done | End::Silent | End::Broken(_) => Fault::Silent,
        };
        // Without any answer it is the network. That can be gone for a few seconds, and a film that has come this far plays on meanwhile.
        let heard = held(&link.state).heard;
        let is_network = !matches!(fault, Fault::Refused(_) | Fault::UnknownServer(_));
        if attempt == 3 && is_network && heard.is_some_and(|heard| heard.max(began).elapsed() < Duration::from_secs(20)) { attempt -= 1 }
        attempt += 1;
        if attempt < 4 && !matches!(fault, Fault::UnknownServer(_)) { rest(&link, 0.3 * attempt as f64).await; continue }
        {
            let mut state = held(&link.root().state);
            state.fault = Some(fault.clone());
            state.lost = Some(Instant::now());
        }
        // A film that is open waits for its server, however long that is gone. Somebody else decides when it is enough.
        // Of a list whose film is open only a piece that is refused is given up, as the next one may be there.
        if if store.is_piece { link.is_opening() || !is_network } else { !store.is_open() } { return store.ends(id, Some(fault)) }
        misses += 1;
        (attempt, patience) = (3, 12.0);
        rest(&link, f64::min(2.0 * misses as f64, 15.0)).await;
    }
}

/// Waits, but no longer than until there is a new address.
async fn rest(link: &Inner, seconds: f64) {
    tokio::time::timeout(Duration::from_secs_f64(seconds), link.renewed.notified()).await.ok();
}

/// Sends one request.
fn ask(store: &Arc<Store>, id: u32, note: &Arc<Mutex<Note>>, goes_back: bool, is_fresh: bool) -> Result<Asking, NetError> {
    let (store, note, link) = (store.clone(), note.clone(), store.link.clone());
    let Some(wanted) = store.wanted(id) else { return Err(NetError::Cancelled) };
    let (place, mut what, line, turn) = link.next_ask(goes_back, is_fresh)?;
    let range = match (wanted.from, wanted.to) {
        (u64::MAX, _) => "bytes=-1048576".to_owned(),
        (from, Some(to)) => format!("bytes={from}-{}", to - 1),
        (from, None) => format!("bytes={from}-"),
    };
    // Some servers only send a list as a whole, and nobody asks for a part of it.
    if !(store.is_piece && wanted.from == 0 && wanted.to.is_none()) { what.headers.push(("Range".into(), range)) }
    what.headers.push(("Accept-Encoding".into(), "identity".into()));
    let mine = line.clone();
    let future = Box::pin(async move {
        let sent = Instant::now();
        let answer = mine.ask(&what, |_| if !store.is_piece { store.placed() }).await;
        let mut stream = match answer { Ok(stream) => stream, Err(problem) => return First::Fails(problem) };
        match judge(&store, id, &note, &stream, &wanted, &place, sent, turn) {
            Verdict::Right => {}
            Verdict::Whole(total) => return First::Whole { stream, total },
            Verdict::End => return First::Nothing,
            Verdict::Refused(pause) => return First::Refuses { status: stream.status, pause },
            Verdict::Wrong => return First::Wrong,
        }
        match stream.next().await {
            Ok(Some(bytes)) => First::Brings { url: stream.url.clone(), stream, bytes },
            Ok(None) => First::Nothing,
            Err(problem) => First::Fails(problem),
        }
    });
    Ok(Asking { future, line, is_fresh, turn })
}

enum Verdict { Right, Whole(Option<u64>), End, Refused(f64), Wrong }

/// "bytes 0-99/1000"
fn range_of(text: &str) -> Option<(u64, u64, Option<u64>)> {
    let (range, total) = text.trim().strip_prefix("bytes")?.trim_start().split_once('/')?;
    let (first, last) = range.split_once('-')?;
    Some((first.trim().parse().ok()?, last.trim().parse().ok()?, total.trim().parse().ok()))
}

#[allow(clippy::too_many_arguments)]
fn judge(store: &Arc<Store>, id: u32, note: &Mutex<Note>, answer: &Stream, wanted: &crate::store::Wanted, place: &Url, sent: Instant, turn: u32) -> Verdict {
    let link = &store.link;
    let status = answer.status;
    let range = answer.headers.get("content-range").and_then(range_of);
    let is_end = wanted.from == u64::MAX;
    let right = range.filter(|(first, last, _)| status == 206 && last >= first && (*first == wanted.from || is_end));
    let (is_right, is_ok) = (right.is_some(), (200..300).contains(&status));
    let total = right.and_then(|(_, _, total)| total);
    {
        let mut state = held(&link.state);
        if matches!(status, 429 | 503) { state.is_crowded = true }
        if state.before.is_some() && turn == state.turn && !store.is_piece {
            if !is_right || (state.length.is_some() && total != state.length) {
                // The new address leads to something else, or nowhere. So nothing that was sent there counts.
                if let Some((url, headers)) = state.before.take() { (state.url, state.headers) = (url, headers) }
                state.direct = None;
                state.turn += 1;
                drop(state);
                link.renewed.notify_waiters();
                return Verdict::Wrong;
            }
            state.before = None;
        }
        let now = Instant::now();
        if is_right || is_ok {
            if state.answer.is_none() { state.answer = Some(now - state.began) }
            let took = (now - sent).as_secs_f64();
            if !is_end && answer.url == *place { state.usual = if state.usual > 0.0 { state.usual * 0.7 + took * 0.3 } else { took } }
        }
        if total.is_some() && !store.is_piece && state.length.is_none() { state.length = total }
    }
    {
        let mut note = held(note);
        note.status = Some(status);
        note.heard = Instant::now();
        if matches!(status, 429 | 503) { note.is_crowded = true }
    }
    if let Some((first, last, total)) = right { store.answered(id, first, last + 1, total); return Verdict::Right }
    // Nothing lies there, as the film is over where nobody said how long it is.
    if status == 416 && store.length().is_none() && wanted.from > 0 { return Verdict::End }
    if is_ok && !is_end { return Verdict::Whole(answer.headers.get("content-length").and_then(|text| text.parse().ok()).filter(|total| *total > 0)) }
    link.ended(&format!("refused with {status}"));
    // 0 for one that names a time of day
    Verdict::Refused(answer.headers.get("retry-after").and_then(|text| text.trim().parse().ok()).unwrap_or(0.0))
}

/// How long nothing may come before the same is asked for again.
fn calm(link: &Inner, note: &Note, extra: usize) -> Duration {
    const LATER: [f64; 4] = [0.0, 2.0, 3.0, 4.0];
    let state = held(&link.state);
    Duration::from_secs_f64(if extra > 0 { LATER[extra.min(3)] } else if note.status.is_some() { 2.0 } else if state.usual > 0.0 {
        ((state.usual * 2.5 + 0.3).max(0.8) * state.slack).min(2.0) } else { 0.7 })
}

async fn attempt_once(store: &Arc<Store>, id: u32, link: &Arc<Inner>) -> End {
    let note = Arc::new(Mutex::new(Note { status: None, is_crowded: false, heard: Instant::now() }));
    let began = Instant::now();
    let (mut pushed, mut extra, mut refused, mut broken) = (began, 0usize, None, None);
    let mut lines = Vec::new();
    match ask(store, id, &note, false, false) { Ok(line) => lines.push(line), Err(NetError::Cancelled) => return End::Done,
        Err(problem) => return End::Broken(problem) }
    // The one that brings something, and which address it went to.
    let mut winner: Option<Stream> = None;
    let mut brought = false;
    let repeats = !link.is_here;
    let mut renewed = Box::pin(link.renewed.notified());
    renewed.as_mut().enable();
    let mut alarm = Box::pin(sleep(calm(link, &held(&note), 0)));
    loop {
        let event = poll_fn(|context| {
            if let Some(stream) = &mut winner && let Poll::Ready(piece) = pin!(stream.next()).poll(context) { return Poll::Ready(Event::Piece(piece)) }
            for (place, line) in lines.iter_mut().enumerate() {
                if let Poll::Ready(first) = line.future.as_mut().poll(context) { return Poll::Ready(Event::First(place, first)) }
            }
            if renewed.as_mut().poll(context).is_ready() { return Poll::Ready(Event::Renewed) }
            if repeats && alarm.as_mut().poll(context).is_ready() { return Poll::Ready(Event::Time) }
            Poll::Pending
        }).await;
        match event {
            Event::Piece(Ok(Some(bytes))) => {
                if extra > 0 {
                    // It was only slow.
                    if !brought { let mut state = held(&link.state); state.slack = (state.slack * 1.5).min(3.0) }
                    lines.clear();
                    extra = 0;
                }
                if !take(store, id, link, &note, bytes) { return End::Done }
                brought = true;
                if link.is_here { store.room(id).await }
            }
            Event::Piece(end) => {
                winner = None;
                if let Err(problem) = end { broken = Some(problem) }
                if lines.is_empty() { break }
            }
            Event::First(place, first) => {
                let line = lines.swap_remove(place);
                match first {
                    First::Brings { stream, bytes, url } => {
                        if line.is_fresh && link.shares() { *held(&LAST) = Some(line.line.clone()) }
                        if line.is_fresh && let Some(list) = &link.list {
                            let mut state = held(&list.state);
                            state.passed += 1;
                            state.line = Some(line.line.clone());
                        }
                        {
                            let mut state = held(&link.state);
                            if line.is_fresh {
                                state.passed += 1;
                                state.slack = (state.slack * 0.8).max(1.0);
                                // The other connection hangs, so nothing more is asked there. What still comes on it may go on.
                                state.line = Some(line.line);
                                link_end(&mut state.ends, "asked without an answer");
                            } else if extra > 0 && !brought { state.slack = (state.slack * 1.5).min(3.0) }
                            if line.turn == state.turn && !store.is_piece { state.direct = Some(url) }
                        }
                        winner = Some(stream);
                        lines.clear();
                        extra = 0;
                        if !take(store, id, link, &note, bytes) { return End::Done }
                        brought = true;
                    }
                    First::Whole { stream, total } => return End::Whole(stream, total),
                    First::Nothing => { if lines.is_empty() && winner.is_none() { return End::Done } }
                    First::Wrong => return End::Again,
                    First::Refuses { status, pause } => { refused = Some((status, pause)); if lines.is_empty() && winner.is_none() { break } }
                    First::Fails(problem) => {
                        link.ended(match problem { NetError::NoHost => "stuck while looking up the server",
                            NetError::Refused | NetError::TimedOut => "stuck while connecting", NetError::Secure => "stuck in the handshake",
                            NetError::Offline => "never sent", _ => "cut off without an answer" });
                        broken = Some(problem);
                        if lines.is_empty() && winner.is_none() { break }
                    }
                }
            }
            Event::Renewed => {
                renewed.set(link.renewed.notified());
                renewed.as_mut().enable();
                if store.is_piece { continue }
                // Whoever waits asks there at once.
                if winner.is_none() { return End::Again }
                pushed = began;
                alarm.as_mut().reset(tokio::time::Instant::now());
            }
            Event::Time => {
                let now = Instant::now();
                let (heard, is_crowded, calm) = { let note = held(&note); (note.heard, note.is_crowded, calm(link, &note, extra)) };
                if now - heard > PATIENCE { link.ended("asked without an answer"); return End::Silent }
                let due = heard.max(pushed) + calm;
                if is_crowded || now < due {
                    alarm.as_mut().reset(tokio::time::Instant::from_std(if is_crowded { heard + PATIENCE + Duration::from_millis(10) } else { due }));
                    continue;
                }
                // The first is still the one to come if the server is only slow, and the latest if it isn't.
                if lines.len() + winner.is_some() as usize > 2 { lines.remove(if winner.is_some() { 0 } else { 1 }); }
                extra += 1;
                pushed = now;
                held(&link.root().state).again += 1;
                // A link that has led somewhere can have run out. So the second one goes back to where it began.
                match ask(store, id, &note, extra.is_multiple_of(2), true) { Ok(line) => lines.push(line), Err(NetError::Cancelled) => return End::Done,
                    Err(problem) => broken = Some(problem) }
                alarm.as_mut().reset(tokio::time::Instant::now() + { let note = held(&note); self::calm(link, &note, extra) });
            }
        }
    }
    // It may have run out. The next one goes back to where it began.
    if !store.is_piece && (refused.is_some() || !brought) { held(&link.state).direct = None }
    match (refused, broken) { (Some((status, pause)), _) => End::Refused(status, pause), (None, Some(problem)) => End::Broken(problem), _ => End::Silent }
}
fn link_end(ends: &mut BTreeMap<String, u32>, how: &str) { *ends.entry(how.to_owned()).or_default() += 1 }

fn take(store: &Arc<Store>, id: u32, link: &Inner, note: &Mutex<Note>, bytes: Bytes) -> bool {
    link.came(bytes.len());
    held(note).heard = Instant::now();
    store.brings(id, bytes)
}

/// All of it from the start, as a server sends it that knows no parts, or that has no end.
async fn flow(store: &Arc<Store>, id: u32, link: &Arc<Inner>, stream: Stream) {
    let (mut stream, mut come, mut tries) = (stream, 0u64, 0);
    let file = store.disk();
    loop {
        // So much came before, when it was sent once already.
        let mut passed = 0u64;
        let fault = loop {
            store.room(id).await;
            let mut bytes = match tokio::time::timeout(PATIENCE, stream.next()).await {
                Ok(Ok(Some(bytes))) => bytes, Ok(Ok(None)) => break None, Ok(Err(_)) | Err(_) => break Some(Fault::Silent) };
            link.came(bytes.len());
            let begins = passed;
            passed += bytes.len() as u64;
            if passed <= come { continue }
            if begins < come { drop(bytes.split_to((come - begins) as usize)) }
            tries = 0;
            let goes_on = match &file {
                Some(file) => {
                    let (to, at) = (file.clone(), come);
                    // The disk can take its time, and others wait for the same thread.
                    let written = tokio::task::block_in_place(|| crate::disk::write_at(&to, &bytes, at));
                    if let Err(problem) = written { return store.ends(id, Some(Fault::Other(problem.to_string()))) }
                    store.is_on_disk(id, come + bytes.len() as u64)
                }
                None => store.brings(id, bytes),
            };
            come = passed;
            if !goes_on { return }
        };
        let missing = store.length().is_some_and(|length| come < length);
        if fault.is_none() && !missing { return store.ends(id, None) }
        // Without a length it is a stream that goes on where it is now, so nothing can be made up for.
        tries += 1;
        if store.length().is_none() || tries > 4 {
            let mut state = held(&link.root().state);
            state.lost = Some(Instant::now());
            state.fault = Some(Fault::Silent);
            drop(state);
            return store.ends(id, Some(fault.unwrap_or(Fault::Silent)));
        }
        stream = loop {
            rest(link, 0.3 * tries as f64).await;
            let Ok((_, mut what, line, _)) = link.next_ask(tries % 2 == 0, true) else { return store.ends(id, Some(Fault::Silent)) };
            what.headers.push(("Accept-Encoding".into(), "identity".into()));
            match tokio::time::timeout(PATIENCE, line.ask(&what, |_| {})).await {
                Ok(Ok(stream)) if (200..300).contains(&stream.status) => break stream, _ => tries += 1 }
            if tries > 4 { return store.ends(id, Some(Fault::Silent)) }
        };
    }
}
