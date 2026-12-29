//! What stremio-core needs from the outside world, passed on to the running `Core`.

use std::cell::Cell;
use std::future::Future;

use chrono::{DateTime, Utc};
use futures::future::{self, BoxFuture, FutureExt};
use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};
use stremio_core::addon_transport::{AddonHTTPTransport, AddonTransport, UnsupportedTransport};
use stremio_core::models::{ctx::Ctx, streaming_server::StreamingServer};
use stremio_core::runtime::{ConditionalSend, Env, EnvError, EnvFuture, TryEnvFuture};
use stremio_core::types::remote_config::ClientInfo;

use url::Url;

use crate::core::Core;
use crate::net::{Request, Response};

const LARGEST_TEXT: usize = 16 * 1024 * 1024;

/// stremio-core only knows this as a type, so what it reaches has to be global.
pub enum PPlayEnv {}

thread_local! {
    static ASKS_AFRESH: Cell<bool> = const { Cell::new(false) };
}

/// The requests that are made in here go all the way to the add-on. Its last answer can still be on
/// the device, with links that have run out.
pub(crate) fn afresh<T>(ask: impl FnOnce() -> T) -> T {
    ASKS_AFRESH.set(true);
    let asked = ask();
    ASKS_AFRESH.set(false);
    asked
}

impl PPlayEnv {
    fn send(request: http::Request<Vec<u8>>) -> BoxFuture<'static, Result<Response, EnvError>> {
        let Some(core) = Core::running() else {
            return future::err(EnvError::Other("The core is stopped".to_owned())).boxed();
        };
        let (parts, body) = request.into_parts();
        let headers = parts.headers.iter().filter_map(|(name, value)| {
            Some((name.as_str().to_owned(), value.to_str().ok()?.to_owned()))
        });
        let mut headers: Vec<_> = headers.collect();
        if ASKS_AFRESH.get() {
            headers.push(("cache-control".to_owned(), "no-cache".to_owned()));
        }
        let is_details = parts.uri.path().contains("/meta/");
        let request = Request {
            method: parts.method.as_str().to_owned(),
            url: parts.uri.to_string(),
            headers,
            body,
        };
        let (id, answer) = core.waiting.add();
        core.app.fetch(id, &request);
        answer
            .map(move |answer| {
                // Before the core has the answer, so that both are there when the app looks.
                if let (true, Ok(response)) = (is_details, &answer) {
                    core.health.origins.learn(&response.body);
                }
                answer.map_err(EnvError::Fetch)
            })
            .boxed()
    }
}

pub(crate) fn can_be_asked(address: &Url) -> bool {
    matches!(address.scheme(), "http" | "https") && address.as_str().parse::<http::Uri>().is_ok()
}

fn read_json<T: DeserializeOwned>(response: Response) -> Result<T, EnvError> {
    // The account service explains a refusal in the body, so that is tried whatever the status.
    serde_json::from_slice(&response.body).map_err(|error| match response.status {
        200 | 201 => EnvError::Serde(error.to_string()),
        status => EnvError::Fetch(format!("The server answered {status}")),
    })
}

impl Env for PPlayEnv {
    fn fetch<IN, OUT>(request: http::Request<IN>) -> TryEnvFuture<OUT>
    where
        IN: Serialize + ConditionalSend + 'static,
        OUT: for<'de> Deserialize<'de> + ConditionalSend + 'static,
    {
        let (parts, body) = request.into_parts();
        let body = match parts.method {
            http::Method::GET | http::Method::HEAD => Ok(vec![]),
            _ => serde_json::to_vec(&body),
        };
        match body {
            Ok(body) => Self::send(http::Request::from_parts(parts, body))
                .map(|response| response.and_then(read_json))
                .boxed(),
            Err(error) => future::err(error.into()).boxed(),
        }
    }

    fn fetch_text(request: http::Request<()>) -> TryEnvFuture<String> {
        Self::send(request.map(|_| vec![]))
            .map(|response| {
                let response = response?;
                if !matches!(response.status, 200 | 201) {
                    let message = format!("The server answered {}", response.status);
                    return Err(EnvError::Fetch(message));
                }
                if response.body.len() > LARGEST_TEXT {
                    return Err(EnvError::Fetch("The answer is too large".to_owned()));
                }
                String::from_utf8(response.body).map_err(|error| EnvError::Fetch(error.to_string()))
            })
            .boxed()
    }

    /// stremio-core takes for granted that an add-on's address can be asked for, and would crash
    /// over one with a quote in its host.
    fn addon_transport(address: &Url) -> Box<dyn AddonTransport> {
        match can_be_asked(address) {
            true => Box::new(AddonHTTPTransport::<Self>::new(address.clone())),
            false => Box::new(UnsupportedTransport::new(address.clone())),
        }
    }

    fn get_storage<T>(key: &str) -> TryEnvFuture<Option<T>>
    where
        T: for<'de> Deserialize<'de> + ConditionalSend + 'static,
    {
        future::ready(match Core::running() {
            Some(core) => core
                .storage
                .read(key)
                .map_err(|error| EnvError::StorageReadError(format!("{key}: {error}"))),
            None => Err(EnvError::StorageUnavailable),
        })
        .boxed()
    }

    fn set_storage<T: Serialize>(key: &str, value: Option<&T>) -> TryEnvFuture<()> {
        let Some(core) = Core::running() else {
            return future::err(EnvError::StorageUnavailable).boxed();
        };
        // Captured now, while the core holds the value still. Written when the save's turn comes.
        let ticket = core.storage.ticket();
        let bytes = match value.map(serde_json::to_vec).transpose() {
            Ok(bytes) => bytes,
            Err(error) => return future::err(error.into()).boxed(),
        };
        let key = key.to_owned();
        async move {
            core.storage
                .write(&key, bytes.as_deref(), ticket)
                .map_err(|error| EnvError::StorageWriteError(format!("{key}: {error}")))
        }
        .boxed()
    }

    fn exec_concurrent<F>(work: F)
    where
        F: Future<Output = ()> + ConditionalSend + 'static,
    {
        if let Some(core) = Core::running() {
            let after = core.clone();
            core.exec.run(work.map(move |_| after.announce()));
        }
    }

    fn exec_sequential<F>(work: F)
    where
        F: Future<Output = ()> + ConditionalSend + 'static,
    {
        if let Some(core) = Core::running() {
            let after = core.clone();
            core.exec.save(work.map(move |_| after.announce()));
        }
    }

    fn now() -> DateTime<Utc> {
        Utc::now()
    }

    fn flush_analytics() -> EnvFuture<'static, ()> {
        future::ready(()).boxed()
    }

    /// Used only for the remote configuration, which PPlay never asks for.
    fn client_info() -> ClientInfo {
        ClientInfo::default()
    }

    /// Used only by the analytics feature, which is left out of the build.
    fn analytics_context(_: &Ctx, _: &StreamingServer, _: &str) -> serde_json::Value {
        serde_json::Value::Null
    }

    #[cfg(debug_assertions)]
    fn log(_: String) {}
}
