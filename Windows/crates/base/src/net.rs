//! Asks servers: what `URLSession` is in the Swift app.
//!
//! All of it happens on two threads of its own, also unpacking what comes, so the window's thread only ever gets what is ready. What is asked can be
//! awaited from any executor, and dropping it ends the request. Connections stay open for the next one, with HTTP/2 where a server has it, and at most
//! six to a server that hasn't.
//!
//! What servers allow to keep is kept on a [`Shelf`], by their own rules. Nothing of a request with [`Cache::Ignore`] ever gets to the disk.

mod connection;
mod line;
mod shelf;

use std::borrow::Cow;
use std::collections::hash_map::Entry;
use std::error::Error as _;
use std::future::Future;
use std::io::ErrorKind;
use std::pin::Pin;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, LazyLock, Mutex, RwLock};
use std::task::{Context, Poll};
use std::time::Duration;

pub use bytes::Bytes;
use bytes::BytesMut;
use http::header::{self, HeaderMap, HeaderName, HeaderValue};
pub use http::Method;
use rustc_hash::FxHashMap;
use serde::Serialize;
use serde::de::DeserializeOwned;
use tokio::sync::{OwnedSemaphorePermit, Semaphore, mpsc, oneshot};
use tokio::task::JoinHandle;
pub use url::Url;

pub use connection::{Connection, connection, is_offline, set_offline};
pub use line::{Line, Stream, Work, go};
pub use shelf::Shelf;
use shelf::{Kept, Use};

use crate::tr_str;

/// What to ask, and how.
#[derive(Clone, Debug)]
pub struct Ask {
    pub url: Url,
    pub method: Method,
    pub headers: Vec<(String, String)>,
    pub body: Option<Vec<u8>>,
    /// The longest silence. It starts again with every piece that comes.
    pub timeout: Duration,
    /// The longest that all of it may take.
    pub total: Option<Duration>,
    pub cache: Cache,
    /// Where answers are kept, if the server allows it.
    pub shelf: Shelf,
    /// Whether to go on to where a server sends one.
    pub follows: bool,
    /// No more than so many bytes.
    pub most: Option<usize>,
}

/// Whether an answer that is kept may do, as `URLRequest.CachePolicy`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Cache {
    /// As the server said how long it lasts. Afterwards the server is asked whether there is another.
    #[default] Usual,
    /// Always a new one, and it isn't kept either.
    Ignore,
    /// Only one that is kept, however old, and [`NetError::NotKept`] otherwise.
    Only,
    /// One that is kept, however old, and otherwise a new one. An answer that says that nothing is there isn't believed for good: it counts as not kept.
    Prefer,
}

/// What can be an address.
pub trait IntoUrl { fn into_url(self) -> Option<Url>; }
impl IntoUrl for Url { fn into_url(self) -> Option<Url> { Some(self) } }
impl IntoUrl for &Url { fn into_url(self) -> Option<Url> { Some(self.clone()) } }
impl IntoUrl for &str { fn into_url(self) -> Option<Url> { Url::parse(self).ok() } }
impl IntoUrl for String { fn into_url(self) -> Option<Url> { Url::parse(&self).ok() } }
impl IntoUrl for &String { fn into_url(self) -> Option<Url> { Url::parse(self).ok() } }

impl Ask {
    /// What is no address gives [`NetError::BadUrl`] once it is asked.
    pub fn get(url: impl IntoUrl) -> Ask {
        static NOWHERE: LazyLock<Url> = LazyLock::new(|| Url::parse("about:blank").unwrap());
        Ask {
            url: url.into_url().unwrap_or_else(|| NOWHERE.clone()),
            method: Method::GET,
            headers: Vec::new(),
            body: None,
            timeout: Duration::from_secs(60),
            total: None,
            cache: Cache::Usual,
            shelf: Shelf::USUAL,
            follows: true,
            most: None,
        }
    }

    pub fn post(url: impl IntoUrl) -> Ask { Ask::get(url).method(Method::POST) }
    pub fn method(mut self, method: Method) -> Ask { self.method = method; self }
    /// Another value for one that is there already.
    pub fn header(mut self, name: impl Into<String>, value: impl Into<String>) -> Ask {
        let name = name.into();
        self.headers.retain(|(other, _)| !other.eq_ignore_ascii_case(&name));
        self.headers.push((name, value.into()));
        self
    }
    pub fn body(mut self, body: impl Into<Vec<u8>>) -> Ask { self.body = Some(body.into()); self }
    /// Posts a value as JSON, unless another way was said.
    pub fn json(mut self, value: &(impl Serialize + ?Sized)) -> Ask {
        if self.method == Method::GET {
            self.method = Method::POST
        }
        match serde_json::to_vec(value) {
            Ok(body) => self.header("Content-Type", "application/json").body(body),
            Err(problem) => {
                log::error!("it can't be sent as JSON: {problem}");
                self
            }
        }
    }
    pub fn timeout(mut self, time: Duration) -> Ask { self.timeout = time; self }
    pub fn total(mut self, time: Duration) -> Ask { self.total = Some(time); self }
    pub fn cache(mut self, cache: Cache) -> Ask { self.cache = cache; self }
    pub fn shelf(mut self, shelf: Shelf) -> Ask { self.shelf = shelf; self }
    pub fn follows(mut self, follows: bool) -> Ask { self.follows = follows; self }
    pub fn most(mut self, bytes: usize) -> Ask { self.most = Some(bytes); self }

    fn said(&self, name: &str) -> Option<&str> { self.headers.iter().find(|(other, _)| other.eq_ignore_ascii_case(name)).map(|(_, value)| value.as_str()) }
}

/// What a server says about its answer. It doesn't matter how a name is written.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Headers(HeaderMap);

impl Headers {
    pub fn get(&self, name: &str) -> Option<&str> { self.0.get(name)?.to_str().ok() }
    pub fn all<'a>(&'a self, name: &str) -> impl Iterator<Item = &'a str> { self.0.get_all(name).into_iter().filter_map(|value| value.to_str().ok()) }
    pub fn iter(&self) -> impl Iterator<Item = (&str, &str)> { self.0.iter().filter_map(|(name, value)| Some((name.as_str(), value.to_str().ok()?))) }
}

impl<A: AsRef<str>, B: AsRef<str>> FromIterator<(A, B)> for Headers {
    fn from_iter<I: IntoIterator<Item = (A, B)>>(list: I) -> Headers {
        let mut map = HeaderMap::new();
        for (name, value) in list {
            if let (Ok(name), Ok(value)) = (HeaderName::from_bytes(name.as_ref().as_bytes()), HeaderValue::from_str(value.as_ref())) {
                map.append(name, value);
            }
        }
        Headers(map)
    }
}

#[derive(Clone, Debug)]
pub struct Answer {
    pub status: u16,
    pub headers: Headers,
    pub body: Bytes,
    /// Where it came from in the end.
    pub url: Url,
}

impl Answer {
    /// From 200 to 299.
    pub fn is_ok(&self) -> bool { (200..300).contains(&self.status) }
    pub fn text(&self) -> String { String::from_utf8_lossy(&self.body).into_owned() }
    pub fn json<T: DeserializeOwned>(&self) -> Option<T> { serde_json::from_slice(&self.body).ok() }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum NetError {
    Offline, TimedOut, NoHost, Refused, Secure, Cancelled, TooLarge,
    /// The connection ended in the middle.
    Lost,
    /// For [`Cache::Only`].
    NotKept,
    BadUrl,
    Other(String),
}

impl NetError {
    /// As Swift's `error.localizedDescription` tells it, in the viewer's language.
    pub fn words(&self) -> String {
        match self {
            NetError::Offline => tr_str!("The Internet connection appears to be offline.").into(),
            NetError::TimedOut => tr_str!("The request timed out.").into(),
            NetError::NoHost => tr_str!("A server with the specified hostname could not be found.").into(),
            NetError::Refused => tr_str!("Could not connect to the server.").into(),
            NetError::Secure => tr_str!("An SSL error has occurred and a secure connection to the server cannot be made.").into(),
            NetError::Cancelled => tr_str!("cancelled").into(),
            NetError::TooLarge => tr_str!("resource exceeds maximum size").into(),
            NetError::Lost => tr_str!("The network connection was lost.").into(),
            NetError::NotKept => tr_str!("resource unavailable").into(),
            NetError::BadUrl => tr_str!("unsupported URL").into(),
            NetError::Other(words) => words.clone(),
        }
    }
}

impl std::fmt::Display for NetError { fn fmt(&self, to: &mut std::fmt::Formatter) -> std::fmt::Result { to.write_str(&self.words()) } }
impl std::error::Error for NetError {}

/// All of an answer. Any status is one: only what kept it from coming is an error.
pub async fn fetch(ask: Ask) -> Result<Answer, NetError> {
    Running(threads().spawn(async move {
        let (total, work) = (ask.total, whole(ask));
        match total { Some(time) => tokio::time::timeout(time, work).await.unwrap_or(Err(NetError::TimedOut)), None => work.await }
    })).await
}

/// An answer piece by piece, for what is large or never ends. It is never kept.
pub async fn open(ask: Ask) -> Result<Flow, NetError> {
    let (said, head) = oneshot::channel();
    // A few pieces ahead. The server waits then, as long as nobody takes them.
    let (pieces, next) = mpsc::channel::<Result<Bytes, NetError>>(4);
    let task = Running(threads().spawn(async move {
        let end = ask.total.map(|time| tokio::time::Instant::now() + time);
        let (wait, most) = (ask.timeout, ask.most);
        let mut coming = match until(end, begin(&ask, None)).await { Ok(coming) => coming, Err(problem) => { let _ = said.send(Err(problem)); return } };
        if said.send(Ok((coming.status(), coming.headers(), coming.url.clone()))).is_err() { return }
        let mut count = 0;
        loop {
            let piece = match until(end, coming.next(wait)).await { Ok(Some(piece)) => Ok(piece), Ok(None) => return, Err(problem) => Err(problem) };
            count += piece.as_ref().map_or(0, Bytes::len);
            let piece = if most.is_some_and(|most| count > most) { Err(NetError::TooLarge) } else { piece };
            let is_over = piece.is_err();
            if pieces.send(piece).await.is_err() || is_over { return }
        }
    }));
    let (status, headers, url) = head.await.unwrap_or(Err(NetError::Cancelled))?;
    Ok(Flow { status, headers, url, next, _task: task })
}

/// An answer that is still coming. Dropping it ends the request.
pub struct Flow { pub status: u16, pub headers: Headers, pub url: Url, next: mpsc::Receiver<Result<Bytes, NetError>>, _task: Running<()> }

impl Flow {
    /// `None` at the end. Nothing comes after an error.
    pub async fn next(&mut self) -> Option<Result<Bytes, NetError>> { self.next.recv().await }
    pub fn is_ok(&self) -> bool { (200..300).contains(&self.status) }
}

/// Every request goes to this server, as "<address>/<the host it was for>/<path and query>", until it is `None` again. For the made-up account and add-ons of
/// scripts/demo.
pub fn send_all_to(base: Option<Url>) { *DEMO.write().unwrap() = base }

static DEMO: RwLock<Option<Url>> = RwLock::new(None);

/// The path stays exactly as it was: the ids of episodes have a %3A in them.
pub fn moved(url: &Url, base: &Url) -> Option<Url> {
    let host = url.host_str()?;
    if (url.scheme(), url.host(), url.port()) == (base.scheme(), base.host(), base.port()) { return Some(url.clone()) }
    let query = url.query().map(|query| format!("?{query}")).unwrap_or_default();
    Url::parse(&format!("{}/{host}{}{query}", base.as_str().trim_end_matches('/'), url.path())).ok()
}

// The work on the net's own threads.

fn threads() -> &'static tokio::runtime::Handle {
    static THREADS: LazyLock<tokio::runtime::Runtime> = LazyLock::new(|| {
        tokio::runtime::Builder::new_multi_thread()
            .worker_threads(2)
            .thread_name("net")
            .max_blocking_threads(8)
            .thread_keep_alive(Duration::from_secs(10))
            .enable_all()
            .build()
            .expect("threads can be started")
    });
    THREADS.handle()
}

/// Ends with whoever waits for it.
struct Running<T>(JoinHandle<T>);

impl<T> Drop for Running<T> { fn drop(&mut self) { self.0.abort() } }

impl<T> Future for Running<Result<T, NetError>> {
    type Output = Result<T, NetError>;
    fn poll(mut self: Pin<&mut Self>, context: &mut Context) -> Poll<Self::Output> {
        Pin::new(&mut self.0).poll(context).map(|result| {
            result.unwrap_or_else(|problem| {
                if problem.is_panic() {
                    log::error!("a request stopped: {problem}")
                }
                Err(NetError::Cancelled)
            })
        })
    }
}

async fn until<T>(end: Option<tokio::time::Instant>, work: impl Future<Output = Result<T, NetError>>) -> Result<T, NetError> {
    match end { Some(end) => tokio::time::timeout_at(end, work).await.unwrap_or(Err(NetError::TimedOut)), None => work.await }
}

fn client() -> Result<&'static reqwest::Client, NetError> {
    static CLIENT: LazyLock<Result<reqwest::Client, String>> = LazyLock::new(|| {
        // Ring is small and needs no tools of its own to build. It is called old only because it cannot yet agree on keys that are safe from quantum computers.
        #[allow(deprecated)]
        let _ = rustls::crypto::ring::default_provider().install_default();
        reqwest::Client::builder()
            .user_agent(concat!("PPlay/", env!("CARGO_PKG_VERSION")))
            // Each step is taken here, so that each can be kept.
            .redirect(reqwest::redirect::Policy::none())
            .referer(false)
            .connect_timeout(Duration::from_secs(30))
            .pool_idle_timeout(Duration::from_secs(90))
            .pool_max_idle_per_host(MOST_AT_ONCE)
            .tcp_nodelay(true)
            .tcp_keepalive(Duration::from_secs(60))
            .http2_adaptive_window(true)
            .build().map_err(|problem| problem.to_string())
    });
    CLIENT.as_ref().map_err(|problem| NetError::Other(problem.clone()))
}

const MOST_AT_ONCE: usize = 6;

/// How many may ask one server at the same time. With HTTP/2 they share one connection, and there is no limit.
struct Gate { places: Arc<Semaphore>, is_open: AtomicBool }

fn gate(url: &Url) -> Arc<Gate> {
    static GATES: LazyLock<Mutex<FxHashMap<String, Arc<Gate>>>> = LazyLock::new(Mutex::default);
    let mut gates = GATES.lock().unwrap();
    // Nobody is at those that only the list has. They are few, but someone may look at thousands of sites.
    if gates.len() > 500 { gates.retain(|_, gate| Arc::strong_count(gate) > 1) }
    match gates.entry(url.origin().ascii_serialization()) {
        Entry::Occupied(gate) => gate.get().clone(),
        Entry::Vacant(place) => place.insert(Arc::new(Gate { places: Arc::new(Semaphore::new(MOST_AT_ONCE)), is_open: AtomicBool::new(false) })).clone(),
    }
}

/// An answer whose head is there.
struct Coming { response: reqwest::Response, url: Url, _place: Option<OwnedSemaphorePermit> }

impl Coming {
    fn status(&self) -> u16 { self.response.status().as_u16() }
    fn headers(&self) -> Headers { Headers(self.response.headers().clone()) }

    async fn next(&mut self, wait: Duration) -> Result<Option<Bytes>, NetError> {
        match tokio::time::timeout(wait, self.response.chunk()).await {
            Ok(Ok(piece)) => Ok(piece),
            Ok(Err(problem)) => Err(reason(&problem)),
            Err(_) => Err(NetError::TimedOut),
        }
    }

    async fn whole(mut self, wait: Duration, most: Option<usize>) -> Result<(Headers, Bytes), NetError> {
        let most = most.unwrap_or(usize::MAX);
        let said = self.response.content_length().unwrap_or(0) as usize;
        if said > most { return Err(NetError::TooLarge) }
        let Some(first) = self.next(wait).await? else { return Ok((self.headers(), Bytes::new())) };
        let Some(second) = self.next(wait).await? else { return if first.len() > most { Err(NetError::TooLarge) } else { Ok((self.headers(), first)) } };
        // A server can say anything, so not more than that is believed at once.
        let mut all = BytesMut::with_capacity(said.min(64 << 20).max(2 * (first.len() + second.len())));
        all.extend_from_slice(&first);
        all.extend_from_slice(&second);
        while let Some(piece) = self.next(wait).await? {
            if all.len() + piece.len() > most { return Err(NetError::TooLarge) }
            all.extend_from_slice(&piece);
        }
        if all.len() > most { return Err(NetError::TooLarge) }
        Ok((self.headers(), all.freeze()))
    }
}

const MOST_STEPS: usize = 20;

/// Goes on from where a server sent one. `None` for an answer that is the last.
fn next_step(ask: &mut Ask, status: u16, headers: &Headers) -> Option<Result<(), NetError>> {
    if !ask.follows || !matches!(status, 301 | 302 | 303 | 307 | 308) { return None }
    let next = ask.url.join(headers.get("location")?).ok()?;
    if !matches!(next.scheme(), "http" | "https") { return Some(Err(NetError::BadUrl)) }
    if status == 303 && ask.method != Method::HEAD || status < 303 && ask.method == Method::POST {
        ask.method = Method::GET;
        ask.body = None;
        ask.headers.retain(|(name, _)| !name.to_ascii_lowercase().starts_with("content-"));
    }
    // What is for one server is for no other.
    if next.origin() != ask.url.origin() {
        ask.headers.retain(|(name, _)| !["authorization", "cookie", "proxy-authorization", "host"].contains(&name.to_ascii_lowercase().as_str()))
    }
    let mut next = next;
    if next.fragment().is_none() { next.set_fragment(ask.url.fragment()) }
    ask.url = next;
    Some(Ok(()))
}

/// Sends it once, to where the demo wants it.
async fn send(ask: &Ask, more: &[(HeaderName, String)]) -> Result<Coming, NetError> {
    if !matches!(ask.url.scheme(), "http" | "https") { return Err(NetError::BadUrl) }
    let base = DEMO.read().unwrap().clone();
    let place = match base { Some(base) => moved(&ask.url, &base).ok_or(NetError::BadUrl)?, None => ask.url.clone() };
    let gate = gate(&place);
    let mut headers = HeaderMap::with_capacity(ask.headers.len() + 4);
    for (name, value) in
        ask.headers.iter().map(|(name, value)| (name.as_str(), value.as_str())).chain(more.iter().map(|(name, value)| (name.as_str(), value.as_str())))
    {
        let (Ok(name), Ok(value)) = (HeaderName::from_bytes(name.as_bytes()), HeaderValue::from_bytes(value.as_bytes())) else {
            return Err(NetError::Other(format!("{name} can't be sent")));
        };
        headers.append(name, value);
    }
    if !headers.contains_key(header::ACCEPT_LANGUAGE)
        && let Ok(languages) = HeaderValue::from_str(&languages())
    {
        headers.insert(header::ACCEPT_LANGUAGE, languages);
    }
    let mut request = client()?.request(ask.method.clone(), place).headers(headers);
    if let Some(body) = &ask.body { request = request.body(body.clone()) }
    // Waiting for others counts as silence too, or one that is stuck would take all with it.
    let sent = tokio::time::timeout(ask.timeout, async {
        let permit = if gate.is_open.load(Ordering::Relaxed) { None } else { gate.places.clone().acquire_owned().await.ok() };
        request.send().await.map(|response| (response, permit))
    }).await;
    let (response, permit) = match sent { Ok(Ok(sent)) => sent, Ok(Err(problem)) => return Err(reason(&problem)), Err(_) => return Err(NetError::TimedOut) };
    let mut permit = permit;
    if response.version() >= http::Version::HTTP_2 {
        if !gate.is_open.swap(true, Ordering::Relaxed) { gate.places.close() }
        permit = None;
    }
    Ok(Coming { response, url: ask.url.clone(), _place: permit })
}

/// Goes all steps to the last answer, without anything that is kept.
async fn begin(ask: &Ask, kept: Option<&[(HeaderName, String)]>) -> Result<Coming, NetError> {
    let mut ask = Cow::Borrowed(ask);
    for _ in 0..MOST_STEPS {
        let coming = send(&ask, kept.unwrap_or_default()).await?;
        if !ask.follows || !(300..400).contains(&coming.status()) { return Ok(coming) }
        let mut next = ask.clone().into_owned();
        match next_step(&mut next, coming.status(), &coming.headers()) { Some(step) => step?, None => return Ok(coming) }
        ask = Cow::Owned(next);
    }
    Err(NetError::Other("too many HTTP redirects".into()))
}

async fn whole(mut ask: Ask) -> Result<Answer, NetError> {
    if ask.url.scheme() == "file" { return file(ask).await }
    let keeps = ask.method == Method::GET && ask.cache != Cache::Ignore && ask.shelf != Shelf::NOWHERE && ask.body.is_none()
        && !["range", "if-none-match", "if-modified-since", "if-range"].iter().any(|name| ask.said(name).is_some())
        && !ask.said("cache-control").is_some_and(|said| said.contains("no-cache") || said.contains("no-store"));
    if !keeps {
        if ask.cache == Cache::Only { return Err(NetError::NotKept) }
        let coming = begin(&ask, None).await?;
        let (status, url) = (coming.status(), coming.url.clone());
        let (headers, body) = coming.whole(ask.timeout, ask.most).await?;
        return Ok(Answer { status, headers, body, url });
    }
    for _ in 0..MOST_STEPS {
        let (status, headers, body) = step(&ask).await?;
        let url = ask.url.clone();
        match next_step(&mut ask, status, &headers) { Some(step) => step?, None => return Ok(Answer { status, headers, body, url }) }
    }
    Err(NetError::Other("too many HTTP redirects".into()))
}

/// One answer, from the shelf or from the server.
async fn step(ask: &Ask) -> Result<(u16, Headers, Bytes), NetError> {
    let most = ask.most.unwrap_or(usize::MAX);
    let found = ask.shelf.find(ask).await;
    let mut asked = Vec::new();
    let found = match found.map(|kept| (kept.may_be_used(ask.cache), kept)) {
        Some((_, kept)) if kept.body.len() > most => return Err(NetError::TooLarge),
        Some((Use::AsItIs, kept)) => return Ok((kept.status, kept.headers, kept.body)),
        Some((Use::AfterAsking(how), kept)) => { asked = how; Some(kept) }
        Some((Use::Not, _)) | None => None,
    };
    if ask.cache == Cache::Only { return Err(NetError::NotKept) }
    let round = ask.shelf.round();
    let coming = send(ask, &asked).await?;
    let status = coming.status();
    let (headers, body) = coming.whole(ask.timeout, ask.most).await?;
    if status == 304 && let Some(kept) = found {
        let kept = kept.renewed(headers);
        let answer = (kept.status, kept.headers.clone(), kept.body.clone());
        ask.shelf.keep(ask, kept, round);
        return Ok(answer);
    }
    if let Some(kept) = Kept::new(ask, status, &headers, &body) { ask.shelf.keep(ask, kept, round) } else if found.is_some() { ask.shelf.drop_one(ask) }
    Ok((status, headers, body))
}

/// A picture of the viewer's own is a file, and asked for in the same way.
async fn file(ask: Ask) -> Result<Answer, NetError> {
    let path = ask.url.to_file_path().map_err(|_| NetError::BadUrl)?;
    let most = ask.most.map_or(u64::MAX, |most| most as u64);
    let read = tokio::task::spawn_blocking(move || if std::fs::metadata(&path)?.len() > most { Ok(None) } else { std::fs::read(&path).map(Some) }).await;
    match read {
        Ok(Ok(Some(bytes))) => Ok(Answer { status: 200, headers: Headers::default(), body: bytes.into(), url: ask.url }),
        Ok(Ok(None)) => Err(NetError::TooLarge),
        Ok(Err(problem)) => Err(NetError::Other(problem.to_string())),
        Err(_) => Err(NetError::Cancelled),
    }
}

/// "de-DE,de;q=0.9,en;q=0.8", as every app on Apple's systems says it.
fn languages() -> String {
    let mut text = String::new();
    for (place, language) in crate::words::AppLanguage::preferred().iter().take(6).enumerate() {
        if place > 0 { text.push(',') }
        text.push_str(language);
        if place > 0 { text.push_str(&format!(";q=0.{}", 10 - place)) }
    }
    text
}

fn reason(problem: &reqwest::Error) -> NetError {
    let problem_or = |found: NetError| if connection::is_known_offline() { NetError::Offline } else { found };
    let (mut source, mut is_lost) = (problem.source(), problem.is_body() || problem.is_decode());
    if problem.is_dns() { return problem_or(NetError::NoHost) }
    while let Some(inner) = source {
        if inner.is::<rustls::Error>() { return NetError::Secure }
        if let Some(inner) = inner.downcast_ref::<std::io::Error>() {
            // rustls hides in there.
            if inner.get_ref().is_some_and(|inner| inner.is::<rustls::Error>()) { return NetError::Secure }
            match inner.kind() {
                ErrorKind::ConnectionRefused | ErrorKind::HostUnreachable | ErrorKind::AddrNotAvailable => return problem_or(NetError::Refused),
                ErrorKind::NetworkUnreachable | ErrorKind::NetworkDown => return NetError::Offline,
                ErrorKind::TimedOut => return problem_or(NetError::TimedOut),
                ErrorKind::ConnectionReset | ErrorKind::ConnectionAborted | ErrorKind::BrokenPipe | ErrorKind::UnexpectedEof => is_lost = true,
                _ => {}
            }
        }
        source = inner.source();
    }
    if problem.is_timeout() {
        problem_or(NetError::TimedOut)
    } else if is_lost {
        problem_or(NetError::Lost)
    } else if problem.is_connect() {
        problem_or(NetError::Refused)
    } else if problem.is_request() {
        problem_or(NetError::Lost)
    } else {
        NetError::Other(problem.to_string())
    }
}

#[cfg(test)]
mod tests;
