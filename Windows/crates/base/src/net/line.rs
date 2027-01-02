//! Connections of their own for somebody with much to fetch, such as a film: beside those that all others share, so that neither waits for the other, and
//! another set whenever one of them hangs. Nothing of it is kept, and what comes is handed on without a stop on the way.

use std::future::Future;
use std::time::Duration;

use bytes::Bytes;
use http::header::{HeaderName, HeaderValue};

use super::{Ask, Headers, MOST_STEPS, NetError, Url, next_step, reason};

/// One set of connections. Cloning it gives the same set.
#[derive(Clone)]
pub struct Line(reqwest::Client);

impl Line {
    /// - `trusts`: also servers that can't prove who they are.
    /// - `is_here`: the server is on this computer, so nobody between may hear of it.
    pub fn new(trusts: bool, is_here: bool) -> Result<Line, NetError> {
        // The one that the others share has to be there first: it says how secrets are kept.
        super::client()?;
        let mut builder = reqwest::Client::builder()
            .user_agent(concat!("PPlay/", env!("CARGO_PKG_VERSION")))
            .redirect(reqwest::redirect::Policy::none())
            .referer(false)
            .no_gzip().no_brotli().no_deflate()
            .connect_timeout(Duration::from_secs(30))
            .pool_idle_timeout(Duration::from_secs(90))
            .pool_max_idle_per_host(4)
            .tcp_nodelay(true)
            .tcp_keepalive(Duration::from_secs(60))
            // A window that grows by itself begins with 64 KB, and a film would wait for the other side again and again at first.
            .http2_initial_stream_window_size(16 << 20)
            .http2_initial_connection_window_size(32 << 20);
        if trusts { builder = builder.tls_danger_accept_invalid_certs(true) }
        if is_here { builder = builder.no_proxy() }
        builder.build().map(Line).map_err(|problem| NetError::Other(problem.to_string()))
    }

    /// Waits for the head of an answer, as long as the connection holds: how long is long enough is for the caller to say.
    /// - `moves`: told of each address that the server sends us on to, before that is asked.
    pub async fn ask(&self, ask: &Ask, mut moves: impl FnMut(&Url)) -> Result<Stream, NetError> {
        let mut ask = ask.clone();
        for _ in 0..MOST_STEPS {
            let response = self.send(&ask).await?;
            let (status, headers) = (response.status().as_u16(), Headers(response.headers().clone()));
            match next_step(&mut ask, status, &headers) {
                Some(step) => { step?; moves(&ask.url) }
                None => return Ok(Stream { status, headers, url: ask.url, response }),
            }
        }
        Err(NetError::Other("too many HTTP redirects".into()))
    }

    async fn send(&self, ask: &Ask) -> Result<reqwest::Response, NetError> {
        if !matches!(ask.url.scheme(), "http" | "https") { return Err(NetError::BadUrl) }
        let place = match super::DEMO.read().unwrap_or_else(|held| held.into_inner()).as_ref() {
            Some(base) => super::moved(&ask.url, base).ok_or(NetError::BadUrl)?,
            None => ask.url.clone(),
        };
        let mut request = self.0.request(ask.method.clone(), place);
        // One that can't be sent is left out. The film may come without it.
        for (name, value) in &ask.headers {
            if let (Ok(name), Ok(value)) = (HeaderName::from_bytes(name.as_bytes()), HeaderValue::from_bytes(value.as_bytes())) {
                request = request.header(name, value) }
        }
        if let Some(body) = &ask.body { request = request.body(body.clone()) }
        request.send().await.map_err(|problem| reason(&problem))
    }
}

/// An answer that is coming. Dropping it ends the request, and its connection too unless all of it has come.
pub struct Stream { pub status: u16, pub headers: Headers, /// Where it comes from in the end.
    pub url: Url, response: reqwest::Response }

impl Stream {
    /// What came next, as it came. `None` at the end. Nothing is lost if nobody waits for this until it is done.
    pub async fn next(&mut self) -> Result<Option<Bytes>, NetError> { self.response.chunk().await.map_err(|problem| reason(&problem)) }
}

/// Work on the net's own threads. Dropping it ends the work.
#[must_use]
pub struct Work(tokio::task::JoinHandle<()>);
impl Drop for Work { fn drop(&mut self) { self.0.abort() } }

/// For what asks for more than one thing and decides in between. Nothing in it may hold up the others there.
pub fn go(work: impl Future<Output = ()> + Send + 'static) -> Work { Work(super::threads().spawn(work)) }
