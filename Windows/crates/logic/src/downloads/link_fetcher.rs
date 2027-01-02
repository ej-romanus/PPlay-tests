//! Fetches direct links.

use super::{DownloadError, DownloadFolder, DownloadId, DownloadProblem, Ending};
use crate::core::Url;
use crate::player::LinkParser;
use pplay_base::exec::{Receiver, Sender, seconds};
use pplay_base::net::{self, Ask, Bytes, Cache, Flow, NetError, Work};
use pplay_base::{blocking, channel, spawn, untracked};
use serde::{Deserialize, Serialize};
use std::cell::{Cell, RefCell};
use std::collections::BTreeMap;
use std::fs::{File, OpenOptions};
use std::future::Future;
use std::io::{self, Seek, SeekFrom, Write};
use std::path::PathBuf;
use std::pin::pin;
use std::rc::Rc;
use std::sync::Arc;
use std::task::Poll;
use std::time::{Duration, Instant};
use rustc_hash::FxHashMap;

/// What happened to a link on its way.
#[derive(Debug)]
pub enum LinkEvent {
    /// The server answers, and so much of the film was here already.
    Began { from: i64 },
    Got { bytes: i64, size: Option<i64> },
    Finished { file: PathBuf, name: Option<String>, r#type: Option<String> },
    /// Trying again makes sense, from where it was if the server allows that.
    Stopped(DownloadError),
    Refused(DownloadProblem),
}

/// Fetches direct links, each into its own file, where the next try goes on. On the Mac the system does this work, also while PPlay is closed. On Windows
/// PPlay does it, so a link goes on when PPlay is opened again. As there, one that loses the connection to the internet waits until it is back.
pub struct LinkFetcher {
    folder: DownloadFolder,
    tell: RefCell<Option<Tell>>,
    jobs: RefCell<FxHashMap<DownloadId, Running>>,
    /// Those that were stopped and haven't closed their files yet.
    leaving: RefCell<FxHashMap<DownloadId, (u64, Rc<Ending>, Option<Work>)>>,
    next: Cell<u64>,
    events: Sender<(DownloadId, u64, Step)>,
    heard: RefCell<Option<Receiver<(DownloadId, u64, Step)>>>,
}

type Tell = Rc<dyn Fn(DownloadId, LinkEvent)>;

struct Running {
    number: u64,
    link: Link,
    /// `None` until the one before it has closed its files, and while it waits for the connection.
    stop: Option<Sender<End>>,
    work: Option<Work>,
    ending: Rc<Ending>,
}

#[derive(Clone)]
struct Link { url: Url, headers: BTreeMap<String, String> }

/// How one ends that was told to stop.
#[derive(Clone, Copy, PartialEq)]
enum End { Keep, Discard }

enum Step { Tell(LinkEvent), Offline, Over }

/// What it takes to go on with a link. The file beside it says how much is there.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub(super) struct LinkResume {
    url: Url,
    #[serde(skip_serializing_if = "Option::is_none")]
    tag: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    modified: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    size: Option<i64>,
}

impl LinkFetcher {
    pub fn new(folder: DownloadFolder) -> LinkFetcher {
        let (events, heard) = channel();
        LinkFetcher { folder, tell: RefCell::default(), jobs: RefCell::default(), leaving: RefCell::default(), next: Cell::new(1), events,
                      heard: RefCell::new(Some(heard)) }
    }

    /// Who hears of everything from now on.
    pub fn listen(&'static self, tell: impl Fn(DownloadId, LinkEvent) + 'static) {
        *self.tell.borrow_mut() = Some(Rc::new(tell));
        let Some(mut heard) = self.heard.take() else { return };
        spawn(async move { while let Some((id, number, step)) = heard.next().await { self.hear(id, number, step) } });
    }

    /// Goes on from what is there of it.
    pub fn start(&'static self, id: DownloadId, url: Url, headers: BTreeMap<String, String>) {
        self.stop(id, End::Keep);
        let number = self.next.replace(self.next.get() + 1);
        let before = self.leaving.borrow().get(&id).map(|(_, ending, _)| ending.clone());
        self.jobs.borrow_mut().insert(id, Running { number, link: Link { url, headers }, stop: None, work: None, ending: Ending::new() });
        let Some(before) = before else { return self.launch(id, number) };
        spawn(async move { before.wait().await; self.launch(id, number) });
    }

    /// Stops, and waits until its file is closed. What is there stays for later.
    pub fn pause(&self, id: DownloadId) -> Rc<Ending> { self.stop(id, End::Keep) }

    /// Stops, and nothing of it is left.
    pub fn drop(&self, id: DownloadId) -> Rc<Ending> { self.stop(id, End::Discard) }

    fn stop(&self, id: DownloadId, end: End) -> Rc<Ending> {
        let job = self.jobs.borrow_mut().remove(&id);
        if let Some(job) = job {
            match &job.stop {
                Some(stop) => {
                    stop.send(end);
                    self.leaving.borrow_mut().insert(id, (job.number, job.ending.clone(), job.work));
                    return job.ending;
                }
                None => job.ending.end(),
            }
        }
        if let Some((_, ending, _)) = self.leaving.borrow().get(&id) { return ending.clone() }
        if end == End::Discard { discard(&self.folder, id) }
        let ending = Ending::new();
        ending.end();
        ending
    }

    fn launch(&self, id: DownloadId, number: u64) {
        let mut jobs = self.jobs.borrow_mut();
        let Some(job) = jobs.get_mut(&id).filter(|job| job.number == number) else { return };
        let (stop, stopped) = channel();
        let (folder, link, events) = (self.folder.clone(), job.link.clone(), self.events.clone());
        job.stop = Some(stop);
        job.work = Some(net::go(async move {
            let mut fetch = Fetch { folder, id, number, link, events, stopped };
            match fetch.run().await {
                Ok(event) => fetch.tell(Step::Tell(event)),
                Err(Why::Stopped(end)) => if end == End::Discard { let folder = fetch.folder.clone(); blocking(move || discard(&folder, id)).await },
                Err(Why::Refused(problem)) => fetch.tell(Step::Tell(LinkEvent::Refused(problem))),
                Err(Why::Net(NetError::Offline)) => return fetch.tell(Step::Offline),
                Err(Why::Net(problem)) => fetch.tell(Step::Tell(LinkEvent::Stopped(problem.into()))),
                Err(Why::Disk(problem)) => fetch.tell(Step::Tell(LinkEvent::Stopped(problem.into()))),
            }
            fetch.tell(Step::Over);
        }));
    }

    fn hear(&'static self, id: DownloadId, number: u64, step: Step) {
        // Not one that another took the place of.
        let is_current = self.jobs.borrow().get(&id).is_some_and(|job| job.number == number);
        match step {
            Step::Tell(event) => if is_current {
                if !matches!(event, LinkEvent::Began { .. } | LinkEvent::Got { .. }) { self.end(id) }
                let tell = self.tell.borrow().clone();
                if let Some(tell) = tell { tell(id, event) }
            },
            Step::Offline => {
                if !is_current { return self.leave(id, number) }
                if let Some(job) = self.jobs.borrow_mut().get_mut(&id) { job.stop = None }
                spawn(async move {
                    // Windows can notice a little later than the request.
                    seconds(3.0).await;
                    while untracked(net::is_offline) { seconds(1.0).await }
                    self.launch(id, number);
                });
            }
            Step::Over => self.leave(id, number),
        }
    }

    /// It has closed its file, and only its last word is still to come.
    fn end(&self, id: DownloadId) { if let Some(job) = self.jobs.borrow_mut().remove(&id) { job.ending.end() } }

    fn leave(&self, id: DownloadId, number: u64) {
        let mut leaving = self.leaving.borrow_mut();
        if leaving.get(&id).is_none_or(|(other, ..)| *other != number) { return }
        if let Some((_, ending, _)) = leaving.remove(&id) { drop(leaving); ending.end() }
    }
}

fn discard(folder: &DownloadFolder, id: DownloadId) {
    folder.drop_resume(id);
    let _ = std::fs::remove_file(folder.part(id));
}

/// One try, on the net's own threads.
struct Fetch {
    folder: DownloadFolder,
    id: DownloadId,
    number: u64,
    link: Link,
    events: Sender<(DownloadId, u64, Step)>,
    stopped: Receiver<End>,
}

enum Why { Stopped(End), Refused(DownloadProblem), Net(NetError), Disk(io::Error) }

impl From<NetError> for Why { fn from(problem: NetError) -> Why { Why::Net(problem) } }
impl From<io::Error> for Why { fn from(problem: io::Error) -> Why { Why::Disk(problem) } }

impl Fetch {
    fn tell(&self, step: Step) { self.events.send((self.id, self.number, step)) }

    async fn run(&mut self) -> Result<LinkEvent, Why> {
        let (folder, id, url) = (self.folder.clone(), self.id, self.link.url.clone());
        let (file, known) = blocking(move || {
            folder.prepare()?;
            let path = folder.part(id);
            let file = OpenOptions::new().create(true).write(true).truncate(false).open(&path)?;
            let length = file.metadata()?.len() as i64;
            let known = folder.resume(id).filter(|known| length > 0 && known.url == url).map(|known| (known, length));
            io::Result::Ok((Arc::new(file), known))
        }).await?;
        let mut flow = self.ask(known.as_ref()).await?;
        let mut start = known.as_ref().map_or(0, |(_, length)| *length);
        if let Some((known, length)) = &known && !goes_on(&flow, known, *length) {
            start = 0;
            // It begins again with this answer if that is all of it. Another part, or none because it is shorter now, is of no use.
            if matches!(flow.status, 206 | 416) { flow = self.ask(None).await? }
        }
        let r#type = flow.headers.get("content-type").map(|kind| kind.split(';').next().unwrap_or_default().trim().to_owned());
        if let Some(problem) = DownloadProblem::of(flow.status, r#type.as_deref()) { return Err(Why::Refused(problem)) }
        let length = flow.headers.get("content-length").and_then(|length| length.parse::<i64>().ok());
        let size = if flow.status == 206 { range(&flow).and_then(|(_, size)| size) } else { length }.or(length.map(|length| length + start)).filter(|size| *size > 0);
        let text = |name: &str| flow.headers.get(name).map(str::to_owned);
        let resume = LinkResume { url: self.link.url.clone(), tag: text("etag"), modified: text("last-modified"), size };
        let (folder, output) = (self.folder.clone(), file.clone());
        blocking(move || {
            output.set_len(start as u64)?;
            (&*output).seek(SeekFrom::Start(start as u64))?;
            folder.keep_resume(&resume, id);
            io::Result::Ok(())
        }).await?;
        self.tell(Step::Tell(LinkEvent::Began { from: start }));
        self.tell(Step::Tell(LinkEvent::Got { bytes: start, size }));
        let written = self.copy(&mut flow, file, start, size).await?;
        if size.is_some_and(|size| written != size) { return Err(Why::Net(NetError::Lost)) }
        Ok(LinkEvent::Finished { file: self.folder.part(self.id), name: suggested_name(&flow), r#type })
    }

    /// - `known`: what was there before, and how much.
    async fn ask(&mut self, known: Option<&(LinkResume, i64)>) -> Result<Flow, Why> {
        // Packed, nobody could say where in the film a piece belongs.
        let mut ask = Ask::get(&self.link.url).cache(Cache::Ignore).header("Accept-Encoding", "identity");
        for (name, value) in &self.link.headers { ask = ask.header(name, value) }
        if let Some((known, length)) = known {
            ask = ask.header("Range", format!("bytes={length}-"));
            let tag = known.tag.as_deref().filter(|tag| !tag.starts_with("W/"));
            if let Some(same) = tag.or(known.modified.as_deref()) { ask = ask.header("If-Range", same) }
        }
        Ok(unless_stopped(&mut self.stopped, net::open(ask)).await.map_err(Why::Stopped)??)
    }

    /// Gives back how much is in the file, and leaves nothing out that has come, however it ends.
    async fn copy(&mut self, flow: &mut Flow, file: Arc<File>, start: i64, size: Option<i64>) -> Result<i64, Why> {
        let (mut written, mut batch, mut waiting, mut last) = (start, Vec::<Bytes>::new(), 0, Instant::now());
        loop {
            let next = unless_stopped(&mut self.stopped, flow.next()).await;
            let end = match next {
                Ok(Some(Ok(piece))) => { waiting += piece.len(); batch.push(piece); None }
                Ok(Some(Err(problem))) => Some(Err(Why::Net(problem))),
                Ok(None) => Some(Ok(())),
                // Nothing of it is wanted.
                Err(End::Discard) => return Err(Why::Stopped(End::Discard)),
                Err(end) => Some(Err(Why::Stopped(end))),
            };
            // In larger parts, because each costs the disk a round. A slow one is still shown as it comes.
            if end.is_none() && waiting < 1 << 20 && last.elapsed() < Duration::from_millis(250) { continue }
            if waiting > 0 {
                let (pieces, output) = (std::mem::take(&mut batch), file.clone());
                blocking(move || { for piece in &pieces { (&*output).write_all(piece)? } io::Result::Ok(()) }).await?;
                written += waiting as i64;
                (waiting, last) = (0, Instant::now());
                self.tell(Step::Tell(LinkEvent::Got { bytes: written, size }));
            }
            match end { None => {} Some(Ok(())) => return Ok(written), Some(Err(why)) => return Err(why) }
        }
    }
}

/// The same file, from where the earlier part ends.
fn goes_on(flow: &Flow, known: &LinkResume, length: i64) -> bool {
    let Some((from, size)) = range(flow).filter(|_| flow.status == 206) else { return false };
    let differs = |name: &str, known: &Option<String>| match (flow.headers.get(name), known) { (Some(now), Some(known)) => now != known, _ => false };
    // Without a word of the server on it, only its size tells that it is the same.
    let is_told = known.tag.is_some() || known.modified.is_some() || known.size.is_some() && known.size == size;
    from == length && is_told && !differs("etag", &known.tag) && !(known.size.is_some() && size.is_some() && known.size != size)
}

/// Where in the film an answer begins, and how long all of it is: "bytes 100-199/200".
fn range(flow: &Flow) -> Option<(i64, Option<i64>)> {
    let (part, size) = flow.headers.get("content-range")?.trim().strip_prefix("bytes")?.trim().split_once('/')?;
    Some((part.split_once('-')?.0.trim().parse().ok()?, size.trim().parse().ok()))
}

/// What the server calls the file, or else the last part of its address.
fn suggested_name(flow: &Flow) -> Option<String> {
    let said = flow.headers.get("content-disposition").and_then(name_in);
    said.or_else(|| flow.url.path_segments()?.next_back().map(LinkParser::decoded)).filter(|name| !name.is_empty())
}

fn name_in(disposition: &str) -> Option<String> {
    let mut plain = None;
    for part in disposition.split(';') {
        let Some((name, value)) = part.split_once('=') else { continue };
        let value = value.trim().trim_matches('"');
        if name.trim().eq_ignore_ascii_case("filename*") {
            if let Some((_, text)) = value.split_once("''") { return Some(LinkParser::decoded(text)) }
        } else if name.trim().eq_ignore_ascii_case("filename") {
            plain = Some(value.to_owned());
        }
    }
    plain
}

/// Does the work unless it is told to stop first.
async fn unless_stopped<T>(stopped: &mut Receiver<End>, work: impl Future<Output = T>) -> Result<T, End> {
    let (mut stop, mut work) = (pin!(stopped.next()), pin!(work));
    std::future::poll_fn(move |context| {
        // `None` when PPlay itself ends.
        if let Poll::Ready(end) = stop.as_mut().poll(context) { return Poll::Ready(Err(end.unwrap_or(End::Keep))) }
        work.as_mut().poll(context).map(Ok)
    }).await
}

#[cfg(test)]
mod tests {
    #[test]
    fn what_the_server_calls_the_file() {
        assert_eq!(super::name_in(r#"attachment; filename="Film.2020.mkv""#).as_deref(), Some("Film.2020.mkv"));
        assert_eq!(super::name_in("attachment; filename=plain.mkv; filename*=UTF-8''F%C3%AAte.mkv").as_deref(), Some("Fête.mkv"));
        assert_eq!(super::name_in("inline"), None);
    }
}
