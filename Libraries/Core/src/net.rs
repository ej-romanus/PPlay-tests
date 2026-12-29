//! Requests the core makes. The app sends them and hands the answers back.

use std::collections::HashMap;
use std::future::Future;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Mutex;

use futures::channel::oneshot;

pub struct Request {
    pub method: String,
    pub url: String,
    pub headers: Vec<(String, String)>,
    pub body: Vec<u8>,
}

pub struct Response {
    pub status: u16,
    pub body: Vec<u8>,
}

pub type Answer = Result<Response, String>;

#[derive(Default)]
pub struct Waiting {
    next: AtomicU64,
    requests: Mutex<HashMap<u64, oneshot::Sender<Answer>>>,
}

impl Waiting {
    /// A number for a new request, and what resolves once that number is answered.
    pub fn add(&self) -> (u64, impl Future<Output = Answer>) {
        let id = self.next.fetch_add(1, Ordering::Relaxed);
        let (sender, receiver) = oneshot::channel();
        self.lock().insert(id, sender);
        (
            id,
            async move { receiver.await.unwrap_or_else(|_| Err("The request was dropped".to_owned())) },
        )
    }

    /// Does nothing if the request is unknown or already answered.
    pub fn answer(&self, id: u64, answer: Answer) {
        let sender = self.lock().remove(&id);
        if let Some(sender) = sender {
            let _ = sender.send(answer);
        }
    }

    fn lock(&self) -> std::sync::MutexGuard<'_, HashMap<u64, oneshot::Sender<Answer>>> {
        self.requests.lock().unwrap_or_else(|held| held.into_inner())
    }
}
