//! Copies a torrent's film out of the engine into a file, and goes on where an earlier copy stopped.

use std::fs::{File, OpenOptions};
use std::io::{self, Seek, SeekFrom, Write};
use std::path::PathBuf;
use std::pin::{Pin, pin};
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering::Relaxed};
use std::task::{Context, Poll, Wake, Waker};
use std::thread::Thread;
use std::time::Duration;

use pplay_base::net::{self, Ask, Cache, NetError};
use pplay_logic::core::Url;
use tokio::sync::oneshot;

/// Why a copy ended early. What is in the file stays, and the next copy goes on from there.
#[derive(Debug)]
pub enum CopyProblem {
    /// The server answered with this status.
    Refused(u16),
    /// The connection was lost before all of it was here.
    CutShort,
    Net(NetError),
    Disk(io::Error),
}

impl From<io::Error> for CopyProblem { fn from(problem: io::Error) -> CopyProblem { CopyProblem::Disk(problem) } }
impl From<NetError> for CopyProblem { fn from(problem: NetError) -> CopyProblem { CopyProblem::Net(problem) } }

#[derive(Clone)]
pub struct FileCopy { file: PathBuf, count: Arc<AtomicU64> }

impl FileCopy {
    pub fn new(to: PathBuf) -> FileCopy { FileCopy { file: to, count: Arc::default() } }

    /// How much of the film is in the file.
    pub fn written(&self) -> u64 { self.count.load(Relaxed) }

    /// Runs on a thread of its own. Dropping what this gives ends it.
    pub async fn run(&self, from: Url, length: u64) -> Result<(), CopyProblem> {
        let (done, over) = oneshot::channel();
        let (file, count) = (self.file.clone(), self.count.clone());
        std::thread::Builder::new().name("torrent copy".into()).spawn(move || {
            let mut done = done;
            let result = here(async {
                // Ends with whoever waits for it, also while nothing comes.
                let (mut copy, mut left) = (pin!(copy(&file, &count, from, length)), pin!(done.closed()));
                std::future::poll_fn(|context| match left.as_mut().poll(context) {
                    Poll::Ready(()) => Poll::Ready(None),
                    Poll::Pending => copy.as_mut().poll(context).map(Some),
                }).await
            });
            if let Some(result) = result { let _ = done.send(result); }
        })?;
        over.await.unwrap_or(Err(CopyProblem::CutShort))
    }
}

async fn copy(file: &PathBuf, count: &AtomicU64, from: Url, length: u64) -> Result<(), CopyProblem> {
    let mut output: File = OpenOptions::new().create(true).write(true).truncate(false).open(file)?;
    let mut start = output.seek(SeekFrom::End(0))?;
    if start > length { empty(&mut output)?; start = 0 }
    count.store(start, Relaxed);
    if start == length { return Ok(()) }

    // People who have the film come and go.
    let mut request = Ask::get(from).cache(Cache::Ignore).timeout(Duration::from_secs(600)).total(Duration::from_secs(30 * 24 * 3600));
    if start > 0 { request = request.header("Range", format!("bytes={start}-")) }
    let mut flow = net::open(request).await?;
    if flow.status != 200 && flow.status != 206 { return Err(CopyProblem::Refused(flow.status)) }
    if flow.status == 200 && start > 0 { empty(&mut output)?; count.store(0, Relaxed) }
    while let Some(piece) = flow.next().await {
        let piece = piece?;
        output.write_all(&piece)?;
        count.fetch_add(piece.len() as u64, Relaxed);
    }
    if count.load(Relaxed) == length { Ok(()) } else { Err(CopyProblem::CutShort) }
}

fn empty(output: &mut File) -> io::Result<()> { output.set_len(0)?; output.seek(SeekFrom::Start(0)).map(drop) }

/// Does the work on this thread, which sleeps while there is nothing to do.
fn here<T>(work: impl Future<Output = T>) -> T {
    struct Bell(Thread);
    impl Wake for Bell { fn wake(self: Arc<Self>) { self.0.unpark() } }
    let (mut work, waker) = (pin!(work), Waker::from(Arc::new(Bell(std::thread::current()))));
    let mut context = Context::from_waker(&waker);
    loop {
        match Pin::as_mut(&mut work).poll(&mut context) { Poll::Ready(value) => return value, Poll::Pending => std::thread::park() }
    }
}
