//! Sends the core's requests.

use super::Url;
use pplay_base::net::{self, Ask, Cache, Method, Shelf};
use std::future::Future;
use std::pin::Pin;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::task::{Context, Poll, Wake, Waker};
use std::time::Duration;

/// What the core wants to know.
#[derive(Clone, Debug)]
pub struct CoreRequest {
    pub url: Url,
    pub method: String,
    pub headers: Vec<(String, String)>,
    pub body: Vec<u8>,
}

/// The status and what came with it, or why there was none.
pub type CoreAnswer = Result<(u16, Vec<u8>), String>;
type Answer = Box<dyn FnOnce(CoreAnswer) + Send>;

/// Sends the core's requests. Answers arrive on a thread of the net, never on the window's.
#[derive(Clone)]
pub struct CoreNetwork {
    send: Arc<dyn Fn(CoreRequest, Answer) + Send + Sync>,
    forget: Arc<dyn Fn() + Send + Sync>,
}

/// Add-ons say how long their answers last, which spares most requests at the next start.
const KEPT: Shelf = Shelf::new("Answers", 64 << 20);
/// They are kept with their addresses, and nobody seals that. So those with a key in them are only remembered while PPlay is open.
const REMEMBERED: Shelf = Shelf::in_memory("Answers of the viewer's own", 16 << 20);

impl CoreNetwork {
    /// For tests.
    pub fn new(send: impl Fn(CoreRequest, Answer) + Send + Sync + 'static, forget: impl Fn() + Send + Sync + 'static) -> CoreNetwork {
        CoreNetwork { send: Arc::new(send), forget: Arc::new(forget) }
    }

    pub fn live() -> CoreNetwork {
        CoreNetwork::new(|request, answer| {
            // What these answer can hold the account's key.
            let is_service = matches!(request.url.host_str(), Some("api.strem.io" | "link.stremio.com"));
            // Add-ons give links that run out sooner than their answers.
            let wants_new = request.headers.iter().any(|(name, value)| name.eq_ignore_ascii_case("cache-control") && value.eq_ignore_ascii_case("no-cache"));
            let ask = CoreNetwork::ask(request);
            let ask = if is_service { ask.cache(Cache::Ignore).shelf(Shelf::NOWHERE) } else {
                let shelf = if has_key(&ask.url) { REMEMBERED } else { KEPT };
                ask.cache(if wants_new { Cache::Ignore } else { Cache::Usual }).shelf(shelf)
            };
            CoreNetwork::fetch(ask, answer);
        }, || {
            // Also what is on its way. It came from the add-ons of an account that is gone.
            KEPT.forget();
            REMEMBERED.forget();
        })
    }

    /// The same without keeping anything, for the demo.
    #[cfg(debug_assertions)]
    pub(super) fn plain() -> CoreNetwork {
        CoreNetwork::new(|request, answer| CoreNetwork::fetch(CoreNetwork::ask(request).cache(Cache::Ignore).shelf(Shelf::NOWHERE), answer), || {})
    }

    fn ask(request: CoreRequest) -> Ask {
        let mut ask = Ask::get(request.url).method(Method::from_bytes(request.method.as_bytes()).unwrap_or(Method::GET));
        ask.headers = request.headers;
        if !request.body.is_empty() { ask = ask.body(request.body) }
        // The longest silence starts again with every byte, so an answer that trickles would never end.
        ask.timeout(Duration::from_secs(30)).total(Duration::from_secs(120))
    }

    fn fetch(ask: Ask, answer: Answer) {
        Errand::run(async move { answer(net::fetch(ask).await.map(|found| (found.status, found.body.into())).map_err(|problem| problem.words())) });
    }

    pub fn send(&self, request: CoreRequest, answer: Answer) { (self.send)(request, answer) }
    /// Drops the answers that were kept. They came from the add-ons of an account that is gone.
    pub fn forget(&self) { (self.forget)() }
}

/// Whether an add-on's address may have something of the viewer's in it. What they set up there, their keys too, comes before the part
/// that is the same for everybody, as in `/realdebrid=…/stream/movie/tt1.json`.
pub fn has_key(url: &Url) -> bool {
    if url.query().is_some() || !url.username().is_empty() || url.password().is_some() { return true }
    let Some(parts) = url.path_segments() else { return true };
    for part in parts {
        if matches!(part, "manifest.json" | "catalog" | "meta" | "stream" | "subtitles" | "addon_catalog") { return false }
        if part.chars().count() >= 12 || part.contains('=') || part.contains("%3D") { return true }
    }
    true
}

/// Work that goes on wherever its news comes from, which is a thread of the net. So an answer takes no way over another thread.
struct Errand {
    work: Mutex<Option<Pin<Box<dyn Future<Output = ()> + Send>>>>,
    /// News came that nobody has looked at.
    is_due: AtomicBool,
}

impl Errand {
    fn run(work: impl Future<Output = ()> + Send + 'static) {
        Arc::new(Errand { work: Mutex::new(Some(Box::pin(work))), is_due: AtomicBool::new(false) }).wake()
    }
}

impl Wake for Errand {
    fn wake(self: Arc<Self>) {
        self.is_due.store(true, Ordering::Release);
        loop {
            // Whoever is at it looks once more after that.
            let Ok(mut work) = self.work.try_lock() else { return };
            while self.is_due.swap(false, Ordering::AcqRel) {
                let Some(now) = work.as_mut() else { return };
                let waker = Waker::from(self.clone());
                if let Poll::Ready(()) = now.as_mut().poll(&mut Context::from_waker(&waker)) { *work = None }
            }
            drop(work);
            // News from between the last look and letting go.
            if !self.is_due.load(Ordering::Acquire) { return }
        }
    }
}
