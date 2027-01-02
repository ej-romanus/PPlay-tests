//! Fetches artwork, makes what is shown of it, and keeps that in memory and on disk.

use std::collections::BTreeMap;
use std::fs::File;
use std::future::Future;
use std::path::{Path, PathBuf};
use std::pin::Pin;
use std::sync::{Arc, LazyLock, Mutex};
use std::time::{Duration, SystemTime};

use pplay_base::net::{self, Ask, Bytes, Url};
use pplay_base::places;
use pplay_draw::Picture;
use pplay_logic::look::Tone;
use rustc_hash::FxHashMap;
use sha2::{Digest, Sha256};

use crate::crew::{Crew, Haste, Hurry};
use crate::cut::{Cut, Drawn};
use crate::memory::{Memory, hash};
use crate::once_for_all::OnceForAll;
use crate::tint::Tint;

/// Gives back what is at an address, or nothing.
pub type Fetch = Arc<dyn Fn(Url) -> Pin<Box<dyn Future<Output = Option<Bytes>> + Send>> + Send + Sync>;

/// Fetches artwork, makes what is shown of it, and keeps that in memory and on disk.
///
/// Everything slow happens on a few threads of its own, and what is kept on disk is written behind all of it. Asking for a picture that
/// is in memory answers at once. Any thread may ask.
#[derive(Clone)]
pub struct Pictures(Arc<Store>);

#[derive(Clone, PartialEq, Eq, Hash)]
struct Wanted { address: Url, cut: Cut }

struct Store {
    folder: PathBuf,
    fetch: Fetch,
    /// What was made.
    memory: Mutex<Memory<Wanted, Picture>>,
    tints: Mutex<Tints>,
    work: Crew,
    /// Storing a picture takes longer than making it, and nobody waits for that.
    filing: Crew,
    // Several views can want the same picture at once. One that was scrolled away wants it no more, so what is on screen
    // doesn't wait for it.
    making: OnceForAll<Wanted, Picture, Hurry>,
    fetching: OnceForAll<Url, Bytes>,
}

#[derive(Default)]
struct Tints {
    /// By the names of the posters' addresses. Read when somebody asks for the first time. Empty for a poster without colour.
    known: Option<BTreeMap<String, String>>,
    /// A view asks each time it is drawn, and working out a name takes a while.
    found: FxHashMap<Url, Option<Option<Tone>>>,
    is_saving: bool,
}

/// Longer than this no picture is.
const MOST: usize = 40 << 20;
const DAY: Duration = Duration::from_secs(24 * 60 * 60);
/// What the files of finished pictures end with. Each says itself what it is.
const ENDING: &str = "cut";

impl Pictures {
    pub fn shared() -> &'static Pictures {
        static SHARED: LazyLock<Pictures> = LazyLock::new(|| Pictures::new(places::cache().join("Pictures"), live()));
        &SHARED
    }

    pub fn new(folder: PathBuf, fetch: Fetch) -> Pictures {
        let threads = if std::thread::available_parallelism().map_or(2, |count| count.get()) >= 6 { 3 } else { 2 };
        let store = Arc::new(Store {
            folder, fetch, memory: Mutex::new(Memory::new(160 << 20)), tints: Mutex::default(), work: Crew::new("pictures", threads),
                filing: Crew::new("filing", 1),
            making: OnceForAll::default(), fetching: OnceForAll::default(),
        });
        // So that the window's thread finds them read.
        let inner = Arc::downgrade(&store);
        store.filing.add(Haste::VeryHigh, move || if let Some(store) = inner.upgrade() { store.known_tint(&Url::parse("about:blank").expect("an address")); });
        Pictures(store)
    }

    // MARK: Pictures

    /// What is in memory, for the first moment of a view.
    pub fn ready(&self, address: Option<&Url>, cut: &Cut) -> Option<Picture> {
        let address = address?;
        self.0.memory.lock().unwrap().get(hash(&(address, cut)), |wanted| wanted.address == *address && wanted.cut == *cut)
    }

    /// Makes the picture unless it is there already. `None` when there is none to be had. Whoever lets go of it waits for it no more, and when
    /// nobody does, it isn't made.
    /// - `haste`: which one is next when several wait.
    pub fn picture(&self, address: &Url, cut: Cut, haste: Haste) -> impl Future<Output = Option<Picture>> + Send + 'static + use<> {
        let (store, wanted) = (self.0.clone(), Wanted { address: address.clone(), cut });
        async move {
            if let Some(ready) = Pictures(store.clone()).ready(Some(&wanted.address), &wanted.cut) { return Some(ready) }
            let work = || {
                let running = store.work.run(haste, make(store.clone(), wanted.clone(), haste));
                let hurry = running.hurry();
                (running, hurry)
            };
            store.making.noted(wanted.clone(), work, |hurry| hurry.up(haste)).await
        }
    }

    /// Makes what will soon be looked at, one after the other and behind everything that is on screen.
    pub fn ahead(&self, addresses: Vec<Url>, cut: Cut) -> impl Future<Output = ()> + Send + 'static + use<> {
        let pictures = self.clone();
        async move { for address in addresses { pictures.picture(&address, cut, Haste::Low).await; } }
    }

    pub fn bytes_in_memory(&self) -> usize { self.0.memory.lock().unwrap().bytes() }

    /// For when the system wants its memory back.
    pub fn forget(&self) { let gone = self.0.memory.lock().unwrap().clear(); drop(gone) }

    /// The tests can keep it busy with this.
    #[cfg(test)]
    pub(crate) fn add(&self, haste: Haste, job: impl FnOnce() + Send + 'static) { self.0.work.add(haste, job) }

    // MARK: Tints

    /// The colour a title gives its page, if its poster has been seen before.
    pub fn known_tint(&self, poster: Option<&Url>) -> Option<Tone> { self.0.known_tint(poster?).flatten() }

    /// The same, fetching the poster if it has to. `None` for a poster without colour.
    pub fn tint(&self, poster: &Url) -> impl Future<Output = Option<Tone>> + Send + 'static + use<> {
        let (store, poster) = (self.0.clone(), poster.clone());
        async move {
            if let Some(known) = store.known_tint(&poster) { return known }
            let (inner, address) = (store.clone(), poster.clone());
            store.work.run(Haste::Normal, async move {
                let data = inner.data(&address).await?;
                inner.keep_tint(&address, || Tint::of_data(&data));
                Some(())
            }).await;
            store.known_tint(&poster).flatten()
        }
    }

    /// Its colour is known, or that it has none.
    pub fn is_tinted(&self, poster: Option<&Url>) -> bool { poster.is_some_and(|poster| self.0.known_tint(poster).is_some()) }

    // MARK: Disk

    /// Throws away what wasn't looked at for longest, until the rest is small enough. Call it when nothing else is going on.
    pub fn tidy(&self) { self.tidy_to(300 << 20) }

    pub fn tidy_to(&self, limit: u64) {
        let folder = self.0.folder.clone();
        self.0.filing.add(Haste::Low, move || {
            let Ok(files) = std::fs::read_dir(&folder) else { return };
            let mut pictures: Vec<(PathBuf, SystemTime, u64)> = files.flatten()
                .filter(|file| Path::new(&file.file_name()).extension().is_some_and(|ending| ending == ENDING))
                .filter_map(|file| { let about = file.metadata().ok()?; Some((file.path(), about.modified().unwrap_or(SystemTime::UNIX_EPOCH),
                    about.len())) }).collect();
            let mut size: u64 = pictures.iter().map(|picture| picture.2).sum();
            if size <= limit { return }
            pictures.sort_by_key(|picture| picture.1);
            for (file, _, bytes) in pictures {
                if size <= limit / 4 * 3 { break }
                let _ = std::fs::remove_file(file);
                size -= bytes;
            }
        });
    }
}

async fn make(store: Arc<Store>, wanted: Wanted, haste: Haste) -> Option<Picture> {
    let file = store.folder.join(format!("{}-{}.{ENDING}", name(&wanted.address), wanted.cut.key()));
    let cut = wanted.cut;
    if let Some(mut drawn) = read(&file) {
        cut.cut_out(&mut drawn);
        return Some(store.hold(drawn, wanted));
    }
    let data = store.data(&wanted.address).await?;
    // Only upright ones are asked for their colour: posters and people. All of it was just decoded, so that costs next to nothing.
    let has_tint = !cut.is_logo && !cut.keeps_shape && cut.size.h > cut.size.w && store.known_tint(&wanted.address).is_none();
    let mut small = None;
    let mut drawn = cut.draw(&data, |pixels| if has_tint { small = Some(Tint::small(pixels)) })?;
    drop(data);
    // On disk it is as it was before something was cut out, because that takes less room, and cutting hardly any time.
    let whole = cut.cuts().then(|| Drawn { pixels: drawn.pixels.clone(), ..drawn });
    cut.cut_out(&mut drawn);
    let (is_whole, address) = (drawn.is_whole, wanted.address.clone());
    let picture = store.hold(drawn, wanted);
    // Whoever waits for the picture waits for neither of these.
    let made = picture.clone();
    store.filing.add(haste, move || {
        let bytes = match &whole { Some(whole) => pack(whole.width, whole.height, &whole.pixels, whole.is_whole),
            None => pack(made.width, made.height, &made.pixels, is_whole) };
        if let Some(bytes) = bytes { let _ = places::write_lightly(&file, &bytes); }
    });
    if let Some(small) = small {
        let inner = store.clone();
        store.filing.add(Haste::VeryHigh, move || inner.keep_tint(&address, || Tint::of(&small?)));
    }
    Some(picture)
}

impl Store {
    fn hold(&self, drawn: Drawn, wanted: Wanted) -> Picture {
        let bytes = drawn.pixels.len();
        let picture = Picture::new(drawn.width, drawn.height, drawn.pixels);
        let hash = hash(&(&wanted.address, &wanted.cut));
        let gone = self.memory.lock().unwrap().put(hash, wanted, picture.clone(), bytes);
        drop(gone);
        picture
    }

    async fn data(&self, address: &Url) -> Option<Bytes> { self.fetching.value(address.clone(), || (self.fetch)(address.clone())).await }

    /// `Some(None)` for a poster without colour.
    fn known_tint(&self, poster: &Url) -> Option<Option<Tone>> {
        let mut tints = self.tints.lock().unwrap();
        if let Some(found) = tints.found.get(poster) { return *found }
        let known = tints.known.get_or_insert_with(|| std::fs::read(self.folder.join("tints.json")).ok().and_then(|saved| serde_json::from_slice(&saved).ok())
            .unwrap_or_default());
        let found = known.get(&name(poster)).map(|hex| Tone::read(hex));
        tints.found.insert(poster.clone(), found);
        found
    }

    /// A poster without colour is remembered too, as an empty text.
    fn keep_tint(self: &Arc<Self>, address: &Url, work_out: impl FnOnce() -> Option<Tone>) {
        if self.known_tint(address).is_some() { return }
        let tint = work_out();
        let mut tints = self.tints.lock().unwrap();
        tints.known.get_or_insert_default().insert(name(address), tint.map_or(String::new(), Tone::hex));
        tints.found.insert(address.clone(), Some(tint));
        if std::mem::replace(&mut tints.is_saving, true) { return }
        drop(tints);
        // Tints come in bursts.
        let store = self.clone();
        let _ = std::thread::Builder::new().name("tints".into()).spawn(move || { std::thread::sleep(Duration::from_secs(2)); store.save_tints() });
    }

    fn save_tints(&self) {
        let json = {
            let mut tints = self.tints.lock().unwrap();
            tints.is_saving = false;
            serde_json::to_vec(tints.known.get_or_insert_default())
        };
        if let Ok(json) = json { let _ = places::write_lightly(&self.folder.join("tints.json"), &json); }
    }
}

// MARK: Files

/// Addresses can be long and hold anything.
fn name(address: &Url) -> String {
    use std::fmt::Write;
    let mut name = String::with_capacity(32);
    for byte in &Sha256::digest(address.as_str().as_bytes())[..16] { let _ = write!(name, "{byte:02x}"); }
    name
}

fn read(file: &Path) -> Option<Drawn> {
    let (data, seen) = { let mut file = File::open(file).ok()?; let mut data = Vec::new(); std::io::Read::read_to_end(&mut file, &mut data).ok()?;
        (data, file.metadata().and_then(|about| about.modified()).ok()) };
    // Nothing notes by itself when a file was last looked at, and `tidy` goes by that. Once a day is enough.
    if let Some(seen) = seen && seen.elapsed().is_ok_and(|age| age > DAY) {
        let _ = File::options().append(true).open(file).and_then(|file| file.set_modified(SystemTime::now()));
    }
    unpack(&data)
}

/// A picture without opacity as a JPEG with all of its colours, and one with it as a PNG.
fn pack(width: u32, height: u32, pixels: &[u8], is_whole: bool) -> Option<Vec<u8>> {
    let mut bytes = Vec::with_capacity(pixels.len() / 8);
    if is_whole {
        let mut writer = jpeg_encoder::Encoder::new(&mut bytes, 90);
        writer.set_sampling_factor(jpeg_encoder::SamplingFactor::R_4_4_4);
        writer.encode(pixels, width.try_into().ok()?, height.try_into().ok()?, jpeg_encoder::ColorType::Rgba).ok()?;
        return Some(bytes);
    }
    let mut writer = png::Encoder::new(&mut bytes, width, height);
    writer.set_color(png::ColorType::Rgba);
    writer.set_depth(png::BitDepth::Eight);
    writer.set_compression(png::Compression::Fast);
    let mut writer = writer.write_header().ok()?;
    // Multiplied with the opacity as it is, because nobody else reads it.
    writer.write_image_data(pixels).ok()?;
    writer.finish().ok()?;
    Some(bytes)
}

fn unpack(data: &[u8]) -> Option<Drawn> {
    use zune_jpeg::zune_core::{bytestream::ZCursor, colorspace::ColorSpace, options::DecoderOptions};
    if data.starts_with(&[0xff, 0xd8]) {
        let mut reader = zune_jpeg::JpegDecoder::new_with_options(ZCursor::new(data), DecoderOptions::new_fast().jpeg_set_out_colorspace(ColorSpace::RGBA));
        let pixels = reader.decode().ok()?;
        let (width, height) = reader.dimensions()?;
        return Some(Drawn { width: width as u32, height: height as u32, pixels, is_whole: true });
    }
    let mut reader = png::Decoder::new(std::io::Cursor::new(data)).read_info().ok()?;
    let mut pixels = vec![0; reader.output_buffer_size()?];
    let info = reader.next_frame(&mut pixels).ok()?;
    (info.color_type == png::ColorType::Rgba).then_some(Drawn { width: info.width, height: info.height, pixels, is_whole: false })
}

// MARK: Network

/// Keeps the originals for a while, because another theme cuts them in another way.
const ORIGINALS: net::Shelf = net::Shelf::new("Originals", 200 << 20);

/// From the internet, or from this device.
pub fn live() -> Fetch {
    Arc::new(|address| Box::pin(async move {
        if address.scheme() == "file" {
            let path = address.to_file_path().ok()?;
            return std::fs::metadata(&path).ok().filter(|about| about.len() <= MOST as u64).and_then(|_| std::fs::read(path).ok()).map(Bytes::from);
        }
        // What is kept is never too old here. A picture can come later, so that there was none isn't believed for good.
        let answer = net::fetch(Ask::get(address).timeout(Duration::from_secs(20)).cache(net::Cache::Prefer).shelf(ORIGINALS).most(MOST)).await.ok()?;
        answer.is_ok().then_some(answer.body)
    }))
}
