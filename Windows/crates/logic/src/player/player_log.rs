//! Which player took a film and why the other one didn't.

use std::fs::{self, OpenOptions};
use std::io::{Seek, SeekFrom, Write};
use std::path::{Path, PathBuf};
use std::sync::LazyLock;
use std::sync::mpsc::{Sender, channel};

use pplay_base::dates::Date;
use pplay_base::net::NetError;
use pplay_base::places;

/// Which player took a film and why the other one didn't, for whoever has to find that out afterwards. It says what a film is made
/// of, and never what it is called or where it comes from.
pub struct PlayerLog;

enum Work { Note { line: String, file: Option<PathBuf>, most: usize }, Finish(Sender<()>) }

impl PlayerLog {
    /// Bytes, for some weeks of films. Half an evening alone can be a hundred lines, and what went wrong is often asked days later.
    pub const MOST: usize = 500_000;

    pub fn file() -> PathBuf { places::kept().join("players.txt") }

    pub fn note(words: &str) { send(words, None, PlayerLog::MOST) }
    pub fn note_in(words: &str, file: &Path, most: usize) { send(words, Some(file.to_owned()), most) }

    /// Everything that was noted before this is in the file.
    pub fn finish() {
        let (done, waits) = channel();
        if let Some(queue) = &*QUEUE && queue.send(Work::Finish(done)).is_ok() { let _ = waits.recv(); }
    }

    /// - `codec`, `light`: as the film's own words for them are kept.
    pub fn words_of_film(codec: &str, bits: i64, size: (i64, i64), light: &str, is_redrawn: bool) -> String {
        format!("{codec} {bits} bits {}x{} {light}{}", size.0, size.1, if is_redrawn { ", stored again" } else { "" })
    }

    /// Without the text, which can have an address in it.
    pub fn words_of_error(error: &NetError) -> String {
        match error {
            NetError::Other(_) => "NetError Other".to_owned(),
            known => format!("NetError {known:?}"),
        }
    }
}

/// One line after the other, on a thread of its own. None if there can't be one, and then nothing is noted.
static QUEUE: LazyLock<Option<Sender<Work>>> = LazyLock::new(|| {
    let (queue, work) = channel();
    std::thread::Builder::new().name("players".to_owned()).spawn(move || {
        let mut has_begun = false;
        for next in work {
            match next {
                Work::Finish(done) => { let _ = done.send(()); }
                Work::Note { line, file: Some(file), most } => write(&line, &file, most),
                Work::Note { line, file: None, most } => {
                    let begins = if has_begun { String::new() } else {
                        format!("{} PPlay {} begins\n", line.split(' ').next().unwrap_or_default(), env!("CARGO_PKG_VERSION"))
                    };
                    has_begun = true;
                    write(&(begins + &line), &PlayerLog::file(), most);
                }
            }
        }
    }).ok().map(|_| queue)
});

fn send(words: &str, file: Option<PathBuf>, most: usize) {
    let line = format!("{} {}\n", Date::now().iso(), words.replace('\n', " "));
    if let Some(queue) = &*QUEUE { let _ = queue.send(Work::Note { line, file, most }); }
}

fn write(new: &str, file: &Path, most: usize) {
    if let Ok(mut old) = OpenOptions::new().write(true).open(file) {
        let size = old.seek(SeekFrom::End(0)).unwrap_or(0);
        if size + new.len() as u64 <= most as u64 {
            let _ = old.write_all(new.as_bytes());
            return;
        }
    }
    // The newer half stays, from the beginning of a line.
    let before = fs::read(file).unwrap_or_default();
    let kept = if before.len() < most / 2 { &before[..] } else {
        let half = &before[before.len() - most / 2..];
        half.iter().position(|letter| *letter == b'\n').map_or(&[][..], |end| &half[end + 1..])
    };
    let _ = places::write_whole(file, &[kept, new.as_bytes()].concat());
}
