//! Against a small server in the test itself.

use std::io::{BufRead, BufReader, Read, Write};
use std::net::{TcpListener, TcpStream};
use std::sync::atomic::AtomicUsize;
use std::time::Instant;

use super::*;
use crate::exec::{all, run_until};

/// What was asked: the first line, and the headers with small names.
#[derive(Clone, Debug)]
struct Asked { line: String, headers: Vec<(String, String)>, body: Vec<u8>, connection: usize }

impl Asked {
    fn path(&self) -> &str { self.line.split(' ').nth(1).unwrap() }
    fn said(&self, name: &str) -> Option<&str> { self.headers.iter().find(|(other, _)| other == name).map(|(_, value)| value.as_str()) }
}

struct Server { address: String, asked: Arc<Mutex<Vec<Asked>>>, most: Arc<AtomicUsize> }

impl Server {
    /// - `answer`: writes all of the answer. `false` closes the connection.
    fn new(answer: impl Fn(&Asked, &mut TcpStream) -> bool + Send + Sync + 'static) -> Server {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let address = format!("http://{}", listener.local_addr().unwrap());
        let (asked, most, open, answer) = (Arc::new(Mutex::new(vec![])), Arc::new(AtomicUsize::new(0)), Arc::new(AtomicUsize::new(0)), Arc::new(answer));
        let (notes, peak) = (asked.clone(), most.clone());
        std::thread::spawn(move || for (connection, stream) in listener.incoming().enumerate() {
            let (notes, peak, open, answer) = (notes.clone(), peak.clone(), open.clone(), answer.clone());
            let mut stream = stream.unwrap();
            std::thread::spawn(move || {
                let mut reader = BufReader::new(stream.try_clone().unwrap());
                while let Some(asked) = read(&mut reader, connection) {
                    peak.fetch_max(open.fetch_add(1, Ordering::SeqCst) + 1, Ordering::SeqCst);
                    notes.lock().unwrap().push(asked.clone());
                    let stays = answer(&asked, &mut stream);
                    open.fetch_sub(1, Ordering::SeqCst);
                    if !stays { let _ = stream.shutdown(std::net::Shutdown::Both); break }
                }
            });
        });
        Server { address, asked, most }
    }

    fn url(&self, path: &str) -> String { format!("{}{path}", self.address) }
    fn count(&self) -> usize { self.asked.lock().unwrap().len() }
    fn last(&self) -> Asked { self.asked.lock().unwrap().last().unwrap().clone() }
}

fn read(reader: &mut BufReader<TcpStream>, connection: usize) -> Option<Asked> {
    let mut lines = vec![];
    loop {
        let mut line = String::new();
        if reader.read_line(&mut line).ok()? == 0 { return None }
        if line.trim().is_empty() { break }
        lines.push(line.trim().to_owned());
    }
    let headers: Vec<_> =
        lines[1..].iter().filter_map(|line| line.split_once(": ")).map(|(name, value)| (name.to_ascii_lowercase(), value.to_owned())).collect();
    let length = headers.iter().find(|(name, _)| name == "content-length").map_or(0, |(_, value)| value.parse().unwrap());
    let mut body = vec![0; length];
    reader.read_exact(&mut body).ok()?;
    Some(Asked { line: lines[0].clone(), headers, body, connection })
}

fn say(to: &mut TcpStream, status: &str, headers: &str, body: &[u8]) -> bool {
    let head = format!("HTTP/1.1 {status}\r\nContent-Length: {}\r\n{headers}\r\n", body.len());
    to.write_all(&[head.as_bytes(), body].concat()).is_ok()
}

fn get(ask: Ask) -> Result<Answer, NetError> { run_until(fetch(ask)) }

/// Writing comes after the answer.
#[track_caller]
fn on_disk(shelf: Shelf, size: impl Fn(u64) -> bool) { soon(|| size(shelf.size())) }

#[track_caller]
fn soon(is_so: impl Fn() -> bool) {
    let begun = Instant::now();
    while !is_so() {
        assert!(begun.elapsed().as_secs() < 5, "it never comes");
        std::thread::sleep(Duration::from_millis(5))
    }
}

#[test]
fn an_answer_comes_back_whole() {
    let server = Server::new(|asked, to| match asked.path() {
        "/nothing" => say(to, "204 No Content", "", b""),
        "/missing" => say(to, "404 Not Found", "", b"no"),
        _ => say(to, "200 OK", "X-Some: one\r\nX-Some: two\r\nContent-Type: application/json\r\n", br#"{"a": [1, 2]}"#),
    });
    let answer = get(Ask::get(server.url("/a%3Ab?q=%20")).cache(Cache::Ignore).header("X-Mine", "1").header("x-mine", "2")).unwrap();
    assert!(answer.is_ok());
    assert_eq!((answer.headers.get("x-SOME"), answer.headers.all("X-Some").count()), (Some("one"), 2));
    assert_eq!(answer.json::<serde_json::Value>().unwrap()["a"][1], 2);
    assert_eq!(answer.text(), r#"{"a": [1, 2]}"#);
    let asked = server.last();
    assert_eq!(asked.line, "GET /a%3Ab?q=%20 HTTP/1.1");
    assert_eq!(asked.said("x-mine"), Some("2"));
    assert!(
        asked.said("accept-encoding").unwrap().contains("br")
            && asked.said("user-agent").unwrap().starts_with("PPlay/")
            && asked.said("accept-language").is_some()
    );
    get(Ask::post(server.url("/")).json(&[1, 2])).unwrap();
    let asked = server.last();
    assert_eq!((asked.line.as_str(), asked.body.as_slice(), asked.said("content-type")), ("POST / HTTP/1.1", &b"[1,2]"[..], Some("application/json")));
    assert_eq!(get(Ask::get(server.url("/missing"))).unwrap().status, 404);
    assert!(get(Ask::get(server.url("/nothing"))).unwrap().body.is_empty());
    assert_eq!(server.asked.lock().unwrap().iter().map(|asked| asked.connection).max(), Some(0), "one connection is enough for one after the other");
}

#[test]
fn what_is_packed_gets_unpacked() {
    let server = Server::new(|_, to| {
        let mut packer = flate2::write::GzEncoder::new(vec![], flate2::Compression::default());
        packer.write_all(&b"again and again ".repeat(1000)).unwrap();
        say(to, "200 OK", "Content-Encoding: gzip\r\n", &packer.finish().unwrap())
    });
    assert_eq!(get(Ask::get(server.url("/")).cache(Cache::Ignore)).unwrap().body, b"again and again ".repeat(1000));
}

#[test]
fn it_goes_where_it_is_sent() {
    let other = Server::new(|_, to| say(to, "200 OK", "", b"here"));
    let there = other.url("/end");
    let server = Server::new(move |asked, to| match asked.path() {
        "/form" => say(to, "302 Found", "Location: /after\r\n", b""),
        "/again" => say(to, "307 Temporary Redirect", "Location: after\r\n", b""),
        "/away" => say(to, "301 Moved", &format!("Location: {there}\r\n"), b""),
        "/round" => say(to, "302 Found", "Location: /round\r\n", b""),
        _ => say(to, "200 OK", "", b"after"),
    });
    let answer = get(Ask::post(server.url("/form")).body(*b"x").cache(Cache::Ignore)).unwrap();
    assert_eq!((answer.url.path(), server.last().line.as_str(), server.last().body.len()), ("/after", "GET /after HTTP/1.1", 0));
    get(Ask::post(server.url("/again")).body(*b"x")).unwrap();
    assert_eq!((server.last().line.as_str(), server.last().body.len()), ("POST /after HTTP/1.1", 1));
    let answer = get(Ask::get(server.url("/away")).header("Authorization", "secret").header("X-Mine", "1").cache(Cache::Ignore)).unwrap();
    assert_eq!((answer.text().as_str(), answer.url.as_str()), ("here", other.url("/end").as_str()));
    assert_eq!(
        (server.last().said("authorization"), other.last().said("authorization"), other.last().said("x-mine")),
        (Some("secret"), None, Some("1")),
        "what is for one server is for no other"
    );
    let answer = get(Ask::get(server.url("/away")).follows(false).cache(Cache::Ignore)).unwrap();
    assert_eq!((answer.status, answer.headers.get("location")), (301, Some(other.url("/end").as_str())));
    assert!(matches!(get(Ask::get(server.url("/round")).cache(Cache::Ignore)), Err(NetError::Other(_))));
}

#[test]
fn only_so_many_at_once() {
    let server = Server::new(|_, to| { std::thread::sleep(Duration::from_millis(20)); say(to, "200 OK", "", b"x") });
    let asks: Vec<_> = (0..30).map(|number| fetch(Ask::get(server.url(&format!("/{number}"))).cache(Cache::Ignore))).collect();
    let answers = run_until(all(asks));
    assert!(answers.iter().all(Result::is_ok));
    assert_eq!(server.most.load(Ordering::SeqCst), MOST_AT_ONCE);
}

#[test]
fn faults_have_names() {
    let server = Server::new(|asked, to| match asked.path() {
        "/silent" => {
            std::thread::sleep(Duration::from_millis(600));
            false
        }
        "/broken" => {
            let _ = to.write_all(b"HTTP/1.1 200 OK\r\nContent-Length: 100\r\n\r\nhalf");
            false
        }
        "/stalls" => {
            let _ = to.write_all(b"HTTP/1.1 200 OK\r\nContent-Length: 100\r\n\r\nhalf");
            std::thread::sleep(Duration::from_millis(600));
            false
        }
        "/slowly" => {
            let _ = to.write_all(b"HTTP/1.1 200 OK\r\nContent-Length: 100\r\n\r\n");
            (0..100).all(|_| {
                std::thread::sleep(Duration::from_millis(20));
                to.write_all(b"x").is_ok()
            })
        }
        "/unsaid" => {
            let _ = to.write_all(b"HTTP/1.1 200 OK\r\nConnection: close\r\n\r\n");
            let _ = to.write_all(&[7; 5000]);
            false
        }
        _ => say(to, "200 OK", "", &[7; 5000]),
    });
    let ask = |path: &str| Ask::get(server.url(path)).cache(Cache::Ignore);
    let short = Duration::from_millis(150);
    assert_eq!(get(ask("/silent").timeout(short)).unwrap_err(), NetError::TimedOut);
    assert_eq!(get(ask("/stalls").timeout(short)).unwrap_err(), NetError::TimedOut);
    assert_eq!(get(ask("/slowly").timeout(short).total(short)).unwrap_err(), NetError::TimedOut);
    assert_eq!(get(ask("/broken")).unwrap_err(), NetError::Lost);
    assert_eq!(get(ask("/")).unwrap().body.len(), 5000);
    for path in ["/", "/unsaid"] {
        assert_eq!(get(ask(path).most(4999)).unwrap_err(), NetError::TooLarge);
        assert_eq!(get(ask(path).most(5000)).unwrap().body.len(), 5000);
    }
    assert_eq!(get(Ask::get("http://127.0.0.1:1/").cache(Cache::Ignore)).unwrap_err(), NetError::Refused);
    assert_eq!(get(Ask::get("no address")).unwrap_err(), NetError::BadUrl);
    assert_eq!(get(Ask::get("ftp://a/")).unwrap_err(), NetError::BadUrl);
    crate::words::AppLanguage::set("de");
    assert_eq!(NetError::TimedOut.words(), "Zeitüberschreitung bei der Anforderung.");
}

#[test]
fn a_flow_comes_in_pieces_and_ends_when_dropped() {
    let ended = Arc::new(AtomicBool::new(false));
    let note = ended.clone();
    let server = Server::new(move |_, to| {
        let _ = to.write_all(b"HTTP/1.1 206 Partial Content\r\nContent-Length: 100000000\r\n\r\n");
        while to.write_all(&[1; 10_000]).is_ok() {}
        note.store(true, Ordering::SeqCst);
        false
    });
    run_until(async move {
        let mut flow = open(Ask::get(server.url("/film")).header("Range", "bytes=0-")).await.unwrap();
        assert_eq!((flow.status, flow.is_ok()), (206, true));
        let mut count = 0;
        while count < 1_000_000 { count += flow.next().await.unwrap().unwrap().len() }
    });
    let begun = Instant::now();
    while !ended.load(Ordering::SeqCst) { assert!(begun.elapsed().as_secs() < 5); std::thread::sleep(Duration::from_millis(5)) }
}

/// What a server that keeps to the rules says, and whether it is asked again.
#[test]
fn answers_are_kept_as_the_server_says() {
    let _alone = crate::tests::own_root();
    static SHELF: Shelf = Shelf::new("Kept answers", 1 << 20);
    let server = Server::new(|asked, to| match asked.path() {
        "/fresh" => say(to, "200 OK", "Cache-Control: public, max-age=\"60\"\r\n", b"fresh"),
        "/old" => say(to, "200 OK", "Cache-Control: max-age=60\r\nAge: 100\r\n", b"old"),
        "/never" => say(to, "200 OK", "Cache-Control: no-store, max-age=60\r\nETag: \"1\"\r\n", b"never"),
        "/tag" if asked.said("if-none-match") == Some("\"1\"") => say(to, "304 Not Modified", "ETag: \"1\"\r\nX-New: yes\r\n", b""),
        "/tag" => say(to, "200 OK", "Cache-Control: no-cache\r\nETag: \"1\"\r\nContent-Type: text/plain\r\n", b"tagged"),
        "/date" if asked.said("if-modified-since").is_some() => {
            say(to, "200 OK", "Last-Modified: Fri, 01 Jan 2027 08:00:00 GMT\r\nCache-Control: max-age=0\r\n", b"another")
        }
        "/date" => say(to, "200 OK", "Last-Modified: Thu, 31 Dec 2026 08:00:00 GMT\r\nCache-Control: max-age=0\r\n", b"one"),
        "/expires" => say(to, "200 OK", "Date: Thu, 31 Dec 2026 08:00:00 GMT\r\nExpires: Thu, 31 Dec 2026 09:00:00 GMT\r\n", b"expires"),
        "/rested" => say(to, "200 OK", "Last-Modified: Wed, 01 Jan 2020 08:00:00 GMT\r\n", b"rested"),
        "/varies" => {
            let words = asked.said("x-kind").unwrap_or("none").to_owned();
            say(to, "200 OK", "Cache-Control: max-age=60\r\nVary: X-Kind, Accept-Encoding\r\n", words.as_bytes())
        }
        "/moves" => say(to, "301 Moved", "Location: /fresh\r\nCache-Control: max-age=60\r\n", b""),
        "/silent" => say(to, "200 OK", "", b"nothing said"),
        "/gone" => say(to, "404 Not Found", "Cache-Control: max-age=60\r\n", b"gone"),
        _ => say(to, "500 Oh", "Cache-Control: max-age=60\r\n", b"fault"),
    });
    let ask = |path: &str| Ask::get(server.url(path)).shelf(SHELF);
    for (path, asked_again, is_kept) in [
        ("/fresh", false, true),
        ("/old", true, false),
        ("/never", true, false),
        ("/tag", true, true),
        ("/date", true, true),
        ("/expires", false, true),
        ("/rested", false, true),
        ("/moves", false, true),
        ("/silent", true, false),
        ("/gone", false, true),
        ("/fault", true, false),
    ] {
        let first = get(ask(path)).unwrap();
        if is_kept { soon(|| get(ask(path).cache(Cache::Only)).is_ok()) }
        let before = server.count();
        let second = get(ask(path)).unwrap();
        assert_eq!(server.count() > before, asked_again, "{path}");
        assert_eq!(second.status, first.status, "{path}");
        match path {
            "/date" => assert_eq!((first.text(), second.text()), ("one".into(), "another".into())),
            _ => assert_eq!(first.body, second.body, "{path}"),
        }
        if path == "/tag" {
            assert_eq!((second.headers.get("x-new"), second.headers.get("content-type")), (Some("yes"), Some("text/plain")))
        }
    }
    // Another kind of the same.
    assert_eq!(get(ask("/varies").header("X-Kind", "a")).unwrap().text(), "a");
    soon(|| get(ask("/varies").header("X-Kind", "a").cache(Cache::Only)).is_ok());
    let before = server.count();
    assert_eq!(get(ask("/varies").header("X-Kind", "a")).unwrap().text(), "a");
    assert_eq!(server.count(), before);
    assert_eq!(get(ask("/varies").header("X-Kind", "b")).unwrap().text(), "b");
    assert_eq!(server.count(), before + 1);

    // However old it is, or never.
    assert_eq!(get(ask("/tag").cache(Cache::Only)).unwrap().text(), "tagged");
    assert_eq!(get(ask("/new").cache(Cache::Only)).unwrap_err(), NetError::NotKept);
    let before = server.count();
    assert_eq!(get(ask("/tag").cache(Cache::Prefer)).unwrap().text(), "tagged");
    assert_eq!(server.count(), before);
    get(ask("/gone").cache(Cache::Prefer)).unwrap();
    get(ask("/fresh").cache(Cache::Ignore)).unwrap();
    get(ask("/fresh").header("Cache-Control", "no-cache")).unwrap();
    assert_eq!(server.count(), before + 3, "that nothing is there isn't believed for good");
    get(ask("/silent").cache(Cache::Prefer)).unwrap();
    soon(|| get(ask("/silent").cache(Cache::Only)).is_ok());
    assert_eq!(get(ask("/silent").cache(Cache::Prefer)).unwrap().text(), "nothing said");
    assert_eq!(server.count(), before + 4);

    SHELF.forget();
    on_disk(SHELF, |now| now == 0);
    assert_eq!(get(ask("/fresh").cache(Cache::Only)).unwrap_err(), NetError::NotKept);
}

#[test]
fn a_full_shelf_lets_go_of_what_nobody_uses() {
    let _alone = crate::tests::own_root();
    for shelf in [Shelf::new("Small", 100_000), Shelf::in_memory("Small in memory", 100_000)] {
        let server = Server::new(|asked, to| {
            let size = if asked.path() == "/large" { 6000 } else { 4000 };
            say(to, "200 OK", "Cache-Control: max-age=60\r\n", &vec![0; size])
        });
        let ask = |path: String| Ask::get(server.url(&path)).shelf(shelf);
        let folder = crate::places::cache().join("Small");
        for number in 0..34 {
            get(ask(format!("/{number}"))).unwrap();
            if number == 20 {
                // Only the first one is used again. On the disk that takes an hour to count.
                if shelf == Shelf::new("Small", 100_000) {
                    soon(|| {
                        std::fs::read_dir(&folder).unwrap().filter(|file| !file.as_ref().unwrap().file_name().to_string_lossy().starts_with('.')).count() == 21
                    });
                    for file in std::fs::read_dir(&folder).unwrap() {
                        std::fs::File::options()
                            .write(true)
                            .open(file.unwrap().path())
                            .unwrap()
                            .set_modified(std::time::SystemTime::now() - Duration::from_secs(7200))
                            .unwrap();
                    }
                }
                get(ask("/0".into())).unwrap();
            }
        }
        let is_there = |path: &str| get(ask(path.into()).cache(Cache::Only)).is_ok();
        soon(|| is_there("/0") && (21..34).all(|number| is_there(&format!("/{number}"))));
        assert!((50_000..=100_000).contains(&shelf.size()), "{}", shelf.size());
        assert!((1..21).filter(|number| !is_there(&format!("/{number}"))).count() >= 12);
        get(ask("/large".into())).unwrap();
        std::thread::sleep(Duration::from_millis(30));
        assert!(!is_there("/large"), "one isn't worth many small ones");
    }
    assert!(!crate::places::cache().join("Small in memory").exists());
}

#[test]
fn the_demo_gets_everything() {
    let base = Url::parse("http://127.0.0.1:7777/").unwrap();
    let to = |url: &str| moved(&Url::parse(url).unwrap(), &base).unwrap().to_string();
    assert_eq!(
        to("https://addon.example/meta/series/kitsu%3A990001%3A1.json?a=b%20c"),
        "http://127.0.0.1:7777/addon.example/meta/series/kitsu%3A990001%3A1.json?a=b%20c"
    );
    assert_eq!(to("http://127.0.0.1:7777/film.mp4"), "http://127.0.0.1:7777/film.mp4");
    assert_eq!(to("http://127.0.0.1:7778/film.mp4"), "http://127.0.0.1:7777/127.0.0.1/film.mp4");
}

#[test]
fn a_file_is_an_address_too() {
    let file = std::env::temp_dir().join(format!("pplay a file {}", std::process::id()));
    std::fs::write(&file, b"mine").unwrap();
    assert_eq!(get(Ask::get(Url::from_file_path(&file).unwrap())).unwrap().text(), "mine");
    assert_eq!(get(Ask::get(Url::from_file_path(&file).unwrap()).most(3)).unwrap_err(), NetError::TooLarge);
    std::fs::remove_file(file).unwrap();
}

#[test]
fn being_offline_is_told() {
    let seen = std::rc::Rc::new(std::cell::RefCell::new(vec![]));
    let notes = seen.clone();
    let _effect = crate::signal::Effect::new(move || notes.borrow_mut().push(is_offline()));
    std::thread::spawn(|| set_offline(Some(true))).join().unwrap();
    crate::exec::run_due();
    set_offline(None);
    crate::exec::run_due();
    assert_eq!(*seen.borrow(), [false, true, false]);
}

/// The system's own trust in certificates, HTTP/2 and brotli, by way of the system's proxy when there is one.
#[test]
#[ignore = "asks a server on the internet"]
fn a_real_server() {
    let ask = |name: &str| fetch(Ask::get(format!("https://index.crates.io/{name}")).cache(Cache::Ignore));
    let begun = Instant::now();
    assert!(run_until(ask("config.json")).unwrap().text().contains("crates.io"));
    let first = begun.elapsed();
    let answers =
        run_until(all(
            ["se/rd/serde", "to/ki/tokio", "lo/g", "3/l/log", "ur/l", "3/u/url", "by/te/bytes", "fl/at/flate2", "re/qw/reqwest", "ri/ng/ring"].map(ask)
        ));
    assert!(answers.iter().all(Result::is_ok) && answers[0].as_ref().unwrap().text().contains("serde"));
    println!("the first took {first:?}, ten more at once {:?}", begun.elapsed() - first);
    assert!(run_until(fetch(Ask::get("https://no-such-host.invalid/").cache(Cache::Ignore))).map_or(true, |answer| !answer.is_ok()));
}

#[test]
fn a_line_has_connections_of_its_own() {
    let other = Server::new(|asked, to| match asked.path() {
        "/film" => say(to, "206 Partial Content", "Content-Encoding: gzip\r\nContent-Range: bytes 2-4/9\r\n", b"raw"),
        // Half of it comes, and no more.
        "/half" => { let _ = to.write_all(b"HTTP/1.1 200 OK\r\nContent-Length: 10\r\n\r\nhalf"); let _ = to.flush(); std::thread::sleep(Duration::from_millis(300)); false }
        _ => { std::thread::sleep(Duration::from_secs(5)); false }
    });
    let there = other.url("/film");
    let first = Server::new(move |_, to| say(to, "302 Found", &format!("Location: {there}\r\n"), b""));
    let began = Instant::now();
    let line = Line::new(false, true).unwrap();
    println!("A line costs {:?}", began.elapsed());
    let mut ask = Ask::get(Url::parse(&first.url("/start")).unwrap());
    for (name, value) in [("Authorization", "secret"), ("X-Mine", "told"), ("Not a name", "left out"), ("Range", "bytes=2-4")] { ask.headers.push((name.into(), value.into())) }
    let (sent, two) = std::sync::mpsc::channel();
    let _work = go({
        let (line, ask) = (line.clone(), ask.clone());
        async move {
            let mut moved = Vec::new();
            let mut stream = line.ask(&ask, |url| moved.push(url.path().to_owned())).await.unwrap();
            let bytes = stream.next().await.unwrap().unwrap();
            let end = stream.next().await.unwrap();
            let _ = sent.send((stream.status, stream.url.path().to_owned(), moved, bytes.to_vec(), end.is_none()));
        }
    });
    // What it gets is as the server sent it, whatever that calls it.
    assert_eq!(two.recv_timeout(Duration::from_secs(5)).unwrap(), (206, "/film".to_owned(), vec!["/film".to_owned()], b"raw".to_vec(), true));
    let asked = other.last();
    assert!(asked.said("authorization").is_none() && asked.said("x-mine") == Some("told") && asked.said("range") == Some("bytes=2-4") && asked.said("accept-encoding").is_none());
    let (sent, two) = std::sync::mpsc::channel();
    let (half, silent) = (Ask::get(Url::parse(&other.url("/half")).unwrap()), Ask::get(Url::parse(&other.url("/silent")).unwrap()));
    let _broken = go({ let (line, sent) = (line.clone(), sent.clone()); async move {
        let mut stream = line.ask(&half, |_| {}).await.unwrap();
        let first = stream.next().await.unwrap().unwrap();
        let _ = sent.send(first.len() == 4 && stream.next().await.is_err());
    } });
    assert!(two.recv_timeout(Duration::from_secs(5)).unwrap());
    // Whoever lets go of the work ends it, and everything in it goes.
    let (held, work) = (Arc::new(()), Arc::new(Mutex::new(None)));
    *work.lock().unwrap() = Some(go({ let held = held.clone(); async move { let _ = line.ask(&silent, |_| {}).await; drop((held, sent)) } }));
    std::thread::sleep(Duration::from_millis(50));
    drop(work);
    soon(|| Arc::strong_count(&held) == 1);
}
