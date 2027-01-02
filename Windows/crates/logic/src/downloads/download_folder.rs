//! Where the films that are kept lie, with the list of them.

use super::{Download, DownloadId, LinkResume};
use base64::prelude::{BASE64_STANDARD, Engine};
use pplay_base::blocking;
use pplay_base::places::write_whole;
use pplay_base::seal::{Problem, Seal};
use pplay_base::tidy::Saved;
use serde::Serialize;
use serde_json::Value;
use std::fs;
use std::io::{self, ErrorKind};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, PoisonError, mpsc};
use std::time::Duration;

/// Where the films that are kept lie, with the list of them.
///
/// Links often have the viewer's own key for a service in them, so the list is sealed. What it takes to play what is complete is there in
/// the open as well: if the key is ever lost, or an older version of PPlay reads the list, the films stay.
#[derive(Clone)]
pub struct DownloadFolder(Arc<Inner>);

struct Inner {
    path: PathBuf,
    seal: Box<dyn Fn() -> Result<Seal, Problem> + Send + Sync>,
    /// Saves one list after the other, on a thread of its own that comes with the first one.
    writer: Mutex<Option<mpsc::Sender<Job>>>,
}

enum Job { Save(Arc<Vec<Download>>), Tell(mpsc::Sender<()>) }

const UNREAD: &str = "List-unread.json";

impl DownloadFolder {
    pub fn new(path: PathBuf, seal: impl Fn() -> Result<Seal, Problem> + Send + Sync + 'static) -> DownloadFolder {
        DownloadFolder(Arc::new(Inner { path, seal: Box::new(seal), writer: Mutex::new(None) }))
    }

    pub fn path(&self) -> &Path { &self.0.path }

    fn list(&self) -> PathBuf { self.0.path.join("List.json") }

    pub fn file(&self, name: &str) -> PathBuf { self.0.path.join(name) }

    // The list

    /// `None` while the list is there but can't be read.
    pub fn read(&self) -> Option<Vec<Download>> {
        let seal = (self.0.seal)().ok()?;
        let data = match fs::read(self.list()) {
            Ok(data) => data,
            Err(problem) => return (problem.kind() == ErrorKind::NotFound).then(Vec::new),
        };
        let (whole, was_open) = opened(&data, &seal);
        let (found, lost) = Saved::list(Some(&whole), &Download::example(), &Download::NEEDED);
        // The next save writes over the list. The films are still there, so whoever looks into it needs to know which is which.
        if lost != Some(0) && let Ok(closed) = seal.close(&data, UNREAD) { let _ = write_whole(&self.file(UNREAD), &closed); }
        if was_open && !seal.is_open() {
            self.close_up(&seal);
            self.save(Arc::new(found.clone()));
        }
        Some(found)
    }

    pub fn save(&self, items: Arc<Vec<Download>>) { self.tell_writer(Job::Save(items)) }

    /// Waits until the list is saved.
    pub fn flush(&self) {
        if self.0.writer.lock().unwrap_or_else(PoisonError::into_inner).is_none() { return }
        let (done, over) = mpsc::channel();
        self.tell_writer(Job::Tell(done));
        let _ = over.recv();
    }

    fn tell_writer(&self, job: Job) {
        let mut writer = self.0.writer.lock().unwrap_or_else(PoisonError::into_inner);
        let to = writer.get_or_insert_with(|| {
            let (sender, jobs) = mpsc::channel();
            let folder = Arc::downgrade(&self.0);
            let work = move || while let Ok(job) = jobs.recv() {
                // Of several in a moment only the last one matters.
                let (mut next, mut waiting) = (None, vec![]);
                for job in std::iter::once(job).chain(jobs.try_iter()) { match job { Job::Save(items) => next = Some(items), Job::Tell(done) => waiting.push(done) } }
                if let (Some(items), Some(folder)) = (next, folder.upgrade()) { DownloadFolder(folder).write(&items) }
                for done in waiting { let _ = done.send(()); }
            };
            if let Err(problem) = std::thread::Builder::new().name("downloads".into()).spawn(work) { log::error!("the list of downloads can't be saved: {problem}") }
            sender
        });
        let _ = to.send(job);
    }

    fn write(&self, items: &[Download]) {
        let Ok(seal) = (self.0.seal)() else { return };
        let Some(kept) = items.iter().map(|item| Kept::new(item, &seal)).collect::<Option<Vec<Kept>>>() else { return };
        let Ok(data) = serde_json::to_vec(&kept) else { return };
        if let Err(problem) = write_whole(&self.list(), &data) { log::warn!("the list of downloads wasn't saved: {problem}") }
    }

    /// Seals what an earlier version left open beside the list.
    fn close_up(&self, seal: &Seal) {
        for file in fs::read_dir(&self.0.path).into_iter().flatten().flatten().map(|entry| entry.path()) {
            let Some(name) = file.file_name().and_then(|name| name.to_str()) else { continue };
            let is_resume = name.ends_with(".resume");
            if !is_resume && name != UNREAD { continue }
            let Ok(data) = fs::read(&file) else { continue };
            if Seal::is_sealed(&data) { continue }
            let is_closed = seal.close(&data, name).is_ok_and(|closed| write_whole(&file, &closed).is_ok());
            // Only one of the two can be fetched again.
            if !is_closed && is_resume { let _ = fs::remove_file(&file); }
        }
    }

    // Going on later

    /// What came of a film so far.
    pub fn part(&self, id: DownloadId) -> PathBuf { self.file(&format!("{id}.part")) }

    /// Keeps what is needed to go on with a link that was stopped. The link is in it. It waits for the disk.
    pub(super) fn keep_resume(&self, resume: &LinkResume, id: DownloadId) {
        let name = resume_name(id);
        let Ok(seal) = (self.0.seal)() else { return };
        let Some(closed) = serde_json::to_vec(resume).ok().and_then(|data| seal.close(&data, &name).ok()) else { return };
        let _ = write_whole(&self.file(&name), &closed);
    }

    /// It waits for the disk.
    pub(super) fn resume(&self, id: DownloadId) -> Option<LinkResume> {
        let name = resume_name(id);
        let data = fs::read(self.file(&name)).ok()?;
        serde_json::from_slice(&(self.0.seal)().ok()?.open(&data, &name)?).ok()
    }

    pub fn drop_resume(&self, id: DownloadId) { let _ = fs::remove_file(self.file(&resume_name(id))); }

    // Films

    pub fn prepare(&self) -> io::Result<()> {
        #[cfg(unix)]
        {
            use std::os::unix::fs::DirBuilderExt;
            fs::DirBuilder::new().recursive(true).mode(0o700).create(&self.0.path)
        }
        #[cfg(not(unix))]
        fs::create_dir_all(&self.0.path)
    }

    /// Moves a film that is complete to its place, and says how large it is.
    pub async fn take(&self, film: PathBuf, name: String) -> io::Result<i64> {
        let folder = self.clone();
        blocking(move || {
            let place = folder.file(&name);
            folder.prepare()?;
            // Whoever looks at a new file first, such as a scanner for viruses, can hold it for a moment, and Windows moves none that is open.
            for wait in [10, 50, 250, 1000] {
                match fs::rename(&film, &place) {
                    Err(problem) if cfg!(windows) && matches!(problem.raw_os_error(), Some(5 | 32)) => std::thread::sleep(Duration::from_millis(wait)),
                    Err(problem) => return Err(problem),
                    Ok(()) => return Ok(fs::metadata(&place)?.len() as i64),
                }
            }
            fs::rename(&film, &place)?;
            Ok(fs::metadata(&place)?.len() as i64)
        }).await
    }

    /// Everything that belongs to one.
    pub async fn remove(&self, id: DownloadId) {
        let folder = self.clone();
        blocking(move || {
            let start = id.to_string();
            for file in fs::read_dir(&folder.0.path).into_iter().flatten().flatten() {
                if file.file_name().to_str().is_some_and(|name| name.starts_with(&start)) { let _ = fs::remove_file(file.path()); }
            }
        }).await
    }

    /// What is left on the device.
    pub fn room(folder: &Path) -> i64 { there(folder).and_then(|folder| fs4::available_space(folder).ok()).map_or(0, |room| i64::try_from(room).unwrap_or(i64::MAX)) }

    /// All that fits on it. `None` if nobody can tell.
    pub fn capacity(folder: &Path) -> Option<i64> { there(folder).and_then(|folder| fs4::total_space(folder).ok()).and_then(|all| i64::try_from(all).ok()) }
}

/// The folder itself is only there after the first download.
fn there(folder: &Path) -> Option<&Path> { folder.ancestors().find(|folder| folder.is_dir()) }

fn resume_name(id: DownloadId) -> String { format!("{id}.resume") }

fn name(id: &str) -> String { format!("download {id}") }

/// How a download lies in the list.
#[derive(Serialize)]
struct Kept {
    #[serde(flatten)]
    item: Download,
    /// All of it. `None` where nothing is sealed.
    #[serde(skip_serializing_if = "Option::is_none")]
    sealed: Option<String>,
}

impl Kept {
    fn new(item: &Download, seal: &Seal) -> Option<Kept> {
        if seal.is_open() { return Some(Kept { item: item.clone(), sealed: None }) }
        let closed = seal.close(&serde_json::to_vec(item).ok()?, &name(&item.id.to_string())).ok()?;
        Some(Kept { item: item.without_links(), sealed: Some(BASE64_STANDARD.encode(closed)) })
    }
}

/// The list with all that is known of each. One whose seal doesn't open has only what is there in the open.
fn opened(data: &[u8], seal: &Seal) -> (Vec<u8>, bool) {
    let Ok(Value::Array(mut all)) = serde_json::from_slice(data) else { return (data.to_vec(), true) };
    let mut was_open = false;
    for one in &mut all {
        let Some(fields) = one.as_object_mut() else { continue };
        let Some(sealed) = fields.remove("sealed") else { was_open = true; continue };
        let id = name(fields.get("id").and_then(Value::as_str).unwrap_or_default());
        let whole = sealed.as_str().and_then(|sealed| BASE64_STANDARD.decode(sealed).ok()).and_then(|sealed| seal.open(&sealed, &id))
            .and_then(|whole| serde_json::from_slice(&whole).ok());
        if let Some(whole) = whole { *one = whole }
    }
    (serde_json::to_vec(&all).unwrap_or_else(|_| data.to_vec()), was_open)
}
