//! Files that are read once and written whenever something in them changed.

use pplay_base::{blocking, channel, places, spawn};
use pplay_base::exec::Sender;
use serde::Serialize;
use serde::de::DeserializeOwned;
use std::cell::{Cell, RefCell};
use std::path::PathBuf;
use std::rc::Rc;
use std::sync::Arc;

/// JSON in a file, for something that lives on the window's thread. Reading, writing and putting it into words all happen on other
/// threads. Of several changes in a moment only the last one is written, and never two at once.
pub struct KeptFile<T> {
    path: PathBuf,
    /// What is to be written. `None` inside takes the file away.
    next: RefCell<Option<Option<Arc<T>>>>,
    is_writing: Cell<bool>,
    waiting: RefCell<Vec<Sender<()>>>,
}

impl<T: Serialize + DeserializeOwned + Send + Sync + 'static> KeptFile<T> {
    pub fn new(path: PathBuf) -> Rc<KeptFile<T>> {
        Rc::new(KeptFile { path, next: RefCell::default(), is_writing: Cell::new(false), waiting: RefCell::default() })
    }

    /// `None` for a file that is missing or damaged.
    pub async fn read(&self) -> Option<T> {
        let path = self.path.clone();
        blocking(move || serde_json::from_slice(&std::fs::read(path).ok()?).ok()).await
    }

    pub fn write(self: &Rc<Self>, value: Arc<T>) { self.put(Some(value)) }

    pub fn remove(self: &Rc<Self>) { self.put(None) }

    fn put(self: &Rc<Self>, value: Option<Arc<T>>) {
        *self.next.borrow_mut() = Some(value);
        if self.is_writing.replace(true) { return }
        let file = self.clone();
        spawn(async move {
            loop {
                let Some(next) = file.next.borrow_mut().take() else { break };
                let path = file.path.clone();
                blocking(move || {
                    // Nothing in it is missed for long: it is asked for again.
                    let _ = match next {
                        Some(value) => serde_json::to_vec(&*value).map_err(Into::into).and_then(|json| places::write_lightly(&path, &json)),
                        None => std::fs::remove_file(path),
                    };
                })
                .await;
            }
            file.is_writing.set(false);
            for one in file.waiting.take() { one.send(()) }
        });
    }

    /// Once everything is on the disk.
    pub async fn flush(&self) {
        if !self.is_writing.get() { return }
        let (sender, mut done) = channel();
        self.waiting.borrow_mut().push(sender);
        done.next().await;
    }
}
