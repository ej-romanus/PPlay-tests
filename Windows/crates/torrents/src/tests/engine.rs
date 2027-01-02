use std::net::TcpListener;
use std::sync::atomic::{AtomicU16, Ordering::Relaxed};
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::Duration;

use pplay_base::exec::{all, run_until, within};
use pplay_base::exec::millis;
use pplay_base::spawn;

use super::{Folder, HASH};
use crate::*;

/// There is one library in the app, so these take turns.
fn turn() -> MutexGuard<'static, ()> { static TURN: Mutex<()> = Mutex::new(()); TURN.lock().unwrap_or_else(|lost| lost.into_inner()) }

/// The library, without a word to anybody outside this PC.
struct AtHome;

impl Machine for AtHome {
    fn start(&self, config: &str) -> Result<u16, String> { Library.start(&format!(r#"{{"noDHT":true,"allowLocalPeers":true,{}"#, &config[1..])) }
    fn stop(&self) { Library.stop() }
    fn set_upload(&self, bytes_per_second: i64) { Library.set_upload(bytes_per_second) }
}

fn real() -> (Folder, TorrentEngine) {
    let (folder, engine) = (Folder::new(), TorrentEngine::with(Arc::new(AtHome)));
    engine.use_folder(folder.0.clone());
    (folder, engine)
}

#[test]
fn two_at_once_get_the_same_engine() {
    let _turn = turn();
    let (_folder, engine) = real();
    run_until(async move {
        assert!(!engine.answers().await);
        let both = all([engine.running(), engine.running()]).await;
        assert!(both[0].is_ok(), "scripts/torrents.sh makes the library: {:?}", both[0]);
        assert_eq!(both[0], both[1]);
        assert!(engine.answers().await);
        engine.close(Player::new()).await;
        assert!(!engine.answers().await);
        assert_eq!(engine.running().await, both[0], "the address stays the same");
        assert!(engine.answers().await);
        engine.close(Player::new()).await;
    });
}

#[test]
fn one_that_is_called_off_leaves_the_other() {
    let _turn = turn();
    let (_folder, engine) = real();
    run_until(async move {
        let first = { let engine = engine.clone(); spawn(async move { let _ = engine.running().await; }) };
        let second = engine.running();
        spawn(async move { first.cancel() });
        second.await.unwrap();
        assert!(engine.answers().await);
        engine.close(Player::new()).await;
    });
}

/// A torrent of one file, as a file of it says it, which nobody has.
fn torrent_file() -> Vec<u8> {
    let pieces = ring::digest::digest(&ring::digest::SHA1_FOR_LEGACY_USE_ONLY, &[0; 1000]);
    let info = [b"d6:lengthi1000e4:name8:Film.mkv12:piece lengthi16384e6:pieces20:".as_slice(), pieces.as_ref(), b"e"].concat();
    [b"d8:announce28:http://127.0.0.1:1/announce?4:info".as_slice(), &info, b"e"].concat()
}

#[test]
fn opens_a_file_and_forgets_it() {
    let _turn = turn();
    let (folder, engine) = real();
    run_until(async move {
        let player = Player::new();
        let (mut magnet, torrent) = engine.open_file(torrent_file(), player).await.unwrap();
        assert_eq!((magnet.title.as_deref(), &magnet.trackers[..]), (Some("Film.mkv"), &["http://127.0.0.1:1/announce?".to_owned()][..]));
        assert_eq!(torrent.play(&mut magnet).unwrap().0.length, 1000);
        let going = engine.activity(&magnet).await.unwrap();
        assert_eq!((going.peers, going.stream_progress, going.files.len()), (0, Some(0.0), 1));
        let kept = || std::fs::read_dir(folder.0.join("Torrents")).unwrap().flatten().any(|file| file.file_name().to_string_lossy().contains(magnet.hash()));
        assert!(kept());
        assert!(engine.forget(&magnet).await);
        assert!(!kept());
        assert_eq!(engine.activity(&magnet).await, None);
        assert!(matches!(engine.open_file(b"no torrent".to_vec(), player).await, Err(TorrentProblem::Failed(_))));
        engine.close(player).await;
        assert!(!engine.forget(&magnet).await);
    });
}

/// Stands in for the library. Its server only answers the heartbeat.
#[derive(Default)]
struct StandIn { said: Mutex<Vec<String>>, port: AtomicU16, refuses: Mutex<Option<String>> }

impl StandIn {
    fn said(&self) -> Vec<String> { std::mem::take(&mut self.said.lock().unwrap()) }
    fn say(&self, words: impl Into<String>) { self.said.lock().unwrap().push(words.into()) }
}

impl Machine for StandIn {
    fn start(&self, config: &str) -> Result<u16, String> {
        std::thread::sleep(Duration::from_millis(20));
        let config: serde_json::Value = serde_json::from_str(config).unwrap();
        self.say(format!("start {}", config["port"]));
        if let Some(reason) = self.refuses.lock().unwrap().take() { return Err(reason) }
        let door = TcpListener::bind("127.0.0.1:0").unwrap();
        let port = door.local_addr().unwrap().port();
        self.port.store(port, Relaxed);
        std::thread::spawn(move || for line in door.incoming() {
            use std::io::{Read, Write};
            let (mut line, mut head) = (line.unwrap(), [0; 2000]);
            let count = line.read(&mut head).unwrap_or(0);
            if count == 0 { return }
            let _ = line.write_all(b"HTTP/1.1 200 OK\r\nContent-Length: 2\r\nConnection: close\r\n\r\n{}");
        });
        Ok(port)
    }
    fn stop(&self) {
        self.say("stop");
        // Its server hangs up on the next one.
        let port = self.port.swap(0, Relaxed);
        if port > 0 { drop(std::net::TcpStream::connect(("127.0.0.1", port))); std::thread::sleep(Duration::from_millis(5)) }
    }
    fn set_upload(&self, bytes_per_second: i64) { self.say(format!("upload {bytes_per_second}")) }
}

fn made_up() -> (Folder, Arc<StandIn>, TorrentEngine) {
    let (folder, machine) = (Folder::new(), Arc::new(StandIn::default()));
    let engine = TorrentEngine::with(machine.clone());
    engine.use_folder(folder.0.clone());
    (folder, machine, engine)
}

#[test]
fn starts_again_when_it_is_gone() {
    let (_folder, machine, engine) = made_up();
    run_until(async move {
        let first = engine.running().await.unwrap();
        millis(20).await;
        assert_eq!(machine.said(), ["stop", "start 0", "upload 262144"]);
        assert_eq!(engine.running().await.unwrap(), first);
        assert_eq!(machine.said(), [""; 0]);
        let port = machine.port.load(Relaxed);
        machine.stop();
        machine.said();
        assert!(!engine.answers().await);
        let second = engine.running().await.unwrap();
        assert_ne!(second, first);
        assert_eq!(engine.server(), Some(second));
        assert_eq!(machine.said()[..2], ["stop".to_owned(), format!("start {port}")]);
    });
}

/// Who leaves while it starts, and who comes right after: nobody gets the address of an engine that is about to stop.
#[test]
fn who_comes_after_the_last_one_gets_a_new_engine() {
    let (_folder, machine, engine) = made_up();
    run_until(async move {
        for wait in [0, 5, 15, 25, 40] {
            let (one, two) = (Player::new(), Player::new());
            let magnet = Magnet::read(HASH).unwrap();
            let first = { let (engine, magnet) = (engine.clone(), magnet.clone()); spawn(async move { let _ = engine.open(&magnet, one).await; }) };
            millis(wait).await;
            first.cancel();
            drop(engine.close(one));
            let _ = engine.open(&magnet, two).await;
            assert!(engine.answers().await, "{wait}");
            millis(30).await;
            assert!(engine.answers().await, "{wait}: a stop from before came last");
            engine.close(two).await;
            assert!(engine.server().is_none() && !engine.answers().await);
        }
        let said = machine.said();
        assert_eq!(said.last().unwrap(), "stop");
    });
}

#[test]
fn stays_while_somebody_needs_it() {
    let (_folder, machine, engine) = made_up();
    run_until(async move {
        // Nobody had a torrent, so there is nothing to stop, and not even a thread for it.
        engine.close(Player::new()).await;
        assert!(machine.said().is_empty() && engine.0.jobs.get().is_none());
        let (one, two, magnet) = (Player::new(), Player::new(), Magnet::read(HASH).unwrap());
        let _ = engine.open(&magnet, one).await;
        let _ = engine.open(&magnet, two).await;
        engine.close(one).await;
        assert!(engine.answers().await);
        engine.close(two).await;
        assert!(!engine.answers().await);
        assert_eq!(machine.said().iter().filter(|said| said.starts_with("start")).count(), 1);
    });
}

#[test]
fn says_why_it_did_not_start() {
    let (folder, machine, engine) = made_up();
    run_until(async move {
        *machine.refuses.lock().unwrap() = Some("no room".into());
        assert_eq!(engine.running().await, Err(TorrentProblem::Failed("no room".into())));
        assert!(engine.running().await.is_ok());
        // A file is where its folder should be.
        engine.close(Player::new()).await;
        std::fs::write(folder.0.join("file"), b"").unwrap();
        engine.use_folder(folder.0.join("file"));
        assert!(matches!(engine.running().await, Err(TorrentProblem::Failed(_))));
    });
}

#[test]
fn never_holds_up_the_window() {
    let (_folder, _machine, engine) = made_up();
    let begun = std::time::Instant::now();
    let running = engine.running();
    spawn(async move { let _ = running.await; });
    drop(engine.close(Player::new()));
    assert!(begun.elapsed() < Duration::from_millis(10));
    assert!(run_until(async move { within(Duration::from_secs(5), engine.running()).await }).unwrap().is_ok());
}
