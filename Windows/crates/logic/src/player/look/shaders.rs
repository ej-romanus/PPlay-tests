//! The shader files that the viewer can pick from, and sets of them.

use super::needs::{PictureEngine, ShaderProblem, engine};
use super::picture_plan::{Display, PicturePlan, Source};
use super::{AnimeLines, PictureSettings};
use crate::core::{Url, address};
use crate::player::{Film, LinkParser};
use pplay_base::net::{Ask, fetch};
use pplay_base::tidy::Saved;
use pplay_base::{Settings, blocking, order, places, tr};
use pplay_draw::geom::Size;
use serde::{Deserialize, Serialize};
use std::fs;
use std::io;
use std::path::{Path, PathBuf};

/// Those that come with PPlay, in the order of their bytes.
const OURS: [&str; 63] = [
    "Anime4K_AutoDownscalePre_x2.glsl", "Anime4K_AutoDownscalePre_x4.glsl", "Anime4K_Clamp_Highlights.glsl", "Anime4K_Darken_Fast.glsl",
    "Anime4K_Darken_HQ.glsl", "Anime4K_Darken_VeryFast.glsl", "Anime4K_Deblur_DoG.glsl", "Anime4K_Deblur_Original.glsl",
    "Anime4K_Denoise_Bilateral_Mean.glsl", "Anime4K_Denoise_Bilateral_Median.glsl", "Anime4K_Denoise_Bilateral_Mode.glsl", "Anime4K_Restore_CNN_L.glsl",
    "Anime4K_Restore_CNN_M.glsl", "Anime4K_Restore_CNN_S.glsl", "Anime4K_Restore_CNN_Soft_L.glsl", "Anime4K_Restore_CNN_Soft_M.glsl",
    "Anime4K_Restore_CNN_Soft_S.glsl", "Anime4K_Restore_CNN_Soft_UL.glsl", "Anime4K_Restore_CNN_Soft_VL.glsl", "Anime4K_Restore_CNN_UL.glsl",
    "Anime4K_Restore_CNN_VL.glsl", "Anime4K_Thin_Fast.glsl", "Anime4K_Thin_HQ.glsl", "Anime4K_Thin_VeryFast.glsl", "Anime4K_Upscale_CNN_x2_L.glsl",
    "Anime4K_Upscale_CNN_x2_M.glsl", "Anime4K_Upscale_CNN_x2_S.glsl", "Anime4K_Upscale_CNN_x2_UL.glsl", "Anime4K_Upscale_CNN_x2_VL.glsl",
    "Anime4K_Upscale_DTD_x2.glsl", "Anime4K_Upscale_Deblur_DoG_x2.glsl", "Anime4K_Upscale_Deblur_Original_x2.glsl",
    "Anime4K_Upscale_Denoise_CNN_x2_L.glsl", "Anime4K_Upscale_Denoise_CNN_x2_M.glsl", "Anime4K_Upscale_Denoise_CNN_x2_S.glsl",
    "Anime4K_Upscale_Denoise_CNN_x2_UL.glsl", "Anime4K_Upscale_Denoise_CNN_x2_VL.glsl", "Anime4K_Upscale_DoG_x2.glsl",
    "Anime4K_Upscale_Original_x2.glsl", "ArtCNN_C4F16.glsl", "ArtCNN_C4F16_Anime.glsl", "ArtCNN_C4F16_Anime_B1.glsl", "ArtCNN_C4F16_Anime_B2.glsl",
    "ArtCNN_C4F16_Anime_S1.glsl", "ArtCNN_C4F16_Anime_S2.glsl", "ArtCNN_C4F16_DN.glsl", "ArtCNN_C4F16_DS.glsl", "ArtCNN_C4F16_Film.glsl",
    "ArtCNN_C4F32.glsl", "ArtCNN_C4F32_Chroma.glsl", "ArtCNN_C4F32_DN.glsl", "ArtCNN_C4F32_DS.glsl", "CfL_Prediction.glsl", "CuNNy-4x16-DS.glsl",
    "CuNNy-8x32-DS.glsl", "FSRCNNX_x2_16-0-4-1.glsl", "KrigBilateral.glsl", "SSimDownscaler.glsl", "SSimSuperRes.glsl", "adaptive-sharpen.glsl",
    "nnedi3-nns128-win8x4.glsl", "nnedi3-nns64-win8x4.glsl", "ravu-zoom-ar-r3.glsl",
];

/// Why a file couldn't be added or renamed.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Problem {
    NotShader,
    NotThere,
    NameTaken,
    /// The disk didn't take it, in the system's words.
    Disk(String),
}

impl Problem {
    pub fn words(&self) -> String {
        match self {
            Problem::NotShader => tr!("That isn’t a shader for mpv. Those are text files with lines that start with //!HOOK."),
            Problem::NotThere => tr!("Nothing could be loaded from that link."),
            Problem::NameTaken => tr!("There is a shader with that name already."),
            Problem::Disk(words) => words.clone(),
        }
    }
}

impl From<io::Error> for Problem { fn from(problem: io::Error) -> Problem { Problem::Disk(problem.to_string()) } }

// What they are

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Group { Yours, Sharper, Restore, Lines, Colour, Smaller, More }

impl Group {
    pub const ALL: [Group; 7] = [Group::Yours, Group::Sharper, Group::Restore, Group::Lines, Group::Colour, Group::Smaller, Group::More];

    pub fn name(self) -> String {
        match self {
            Group::Yours => tr!("Yours"),
            Group::Sharper => tr!("Enlarge"),
            Group::Restore => tr!("Restore and clean"),
            Group::Lines => tr!("Lines and edges"),
            Group::Colour => tr!("Colour detail"),
            Group::Smaller => tr!("Make smaller"),
            Group::More => tr!("Other"),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Weight { Light, Medium, Heavy }

impl Weight {
    pub fn words(self) -> String {
        match self {
            Weight::Light => tr!("Light"),
            Weight::Medium => tr!("Some work"),
            Weight::Heavy => tr!("Heavy"),
        }
    }
}

/// What is known of the files whose names begin so.
struct Known { start: &'static str, group: Group, cost: f64, about: fn() -> String }

const fn known(start: &'static str, group: Group, cost: f64, about: fn() -> String) -> Known { Known { start, group, cost, about } }

/// The first that a name begins with counts.
static KNOWN: [Known; 29] = [
    known("Anime4K_AutoDownscalePre", Group::Smaller, 0.2, || tr!("Keeps the next Anime4K step from doing too much")),
    known("Anime4K_Clamp_Highlights", Group::Restore, 0.3, || tr!("Keeps other Anime4K steps from adding bright edges")),
    known("Anime4K_Darken", Group::Lines, 0.8, || tr!("Darker lines in anime")),
    known("Anime4K_Thin", Group::Lines, 1.0, || tr!("Thinner lines in anime")),
    known("Anime4K_Deblur", Group::Lines, 0.5, || tr!("Takes blur off lines")),
    known("Anime4K_Denoise", Group::Restore, 1.0, || tr!("Takes off noise and keeps edges")),
    known("Anime4K_Restore_CNN_Soft", Group::Restore, 3.0, || tr!("Restores blurred anime, with softer lines")),
    known("Anime4K_Restore", Group::Restore, 3.0, || tr!("Restores blurred or compressed anime")),
    known("Anime4K_Upscale_Denoise", Group::Sharper, 3.0, || tr!("Enlarges anime and takes off noise")),
    known("Anime4K_Upscale", Group::Sharper, 2.9, || tr!("Enlarges anime with bold lines")),
    known("ArtCNN_C4F32_Chroma", Group::Colour, 33.0, || tr!("The most accurate colour for anime")),
    known("ArtCNN_C4F16_Film", Group::Sharper, 9.0, || tr!("Enlarges streamed films and series")),
    known("ArtCNN_C4F16_Anime", Group::Sharper, 9.0, || tr!("Enlarges anime, with lines as if they had just been drawn")),
    known("ArtCNN_C4F16", Group::Sharper, 9.0, || tr!("Enlarges drawings")),
    known("ArtCNN_C4F32", Group::Sharper, 17.0, || tr!("Enlarges drawings, with more detail")),
    known("CuNNy-4x16", Group::Sharper, 8.0, || tr!("Enlarges anime from poor streams")),
    known("CuNNy", Group::Sharper, 58.0, || tr!("Enlarges anime from poor streams, with more detail")),
    known("FSRCNNX", Group::Sharper, 8.0, || tr!("Enlarges films and series, the closest to the original")),
    known("nnedi3-nns128", Group::Sharper, 17.0, || tr!("Enlarges without halos")),
    known("nnedi3", Group::Sharper, 9.0, || tr!("Enlarges without halos")),
    known("ravu", Group::Sharper, 0.8, || tr!("Enlarges films with next to no work")),
    known("SSimSuperRes", Group::Sharper, 1.8, || tr!("Brings back sharpness after enlarging")),
    known("SSimDownscaler", Group::Smaller, 3.2, || tr!("Keeps texture when a film is larger than the screen")),
    known("CAS", Group::Sharper, 0.4, || tr!("Enlarges and sharpens")),
    known("CfL", Group::Colour, 1.2, || tr!("Finds colour edges in the brightness")),
    known("Krig", Group::Colour, 1.2, || tr!("Clean colour edges")),
    known("adaptive-sharpen", Group::Lines, 3.2, || tr!("Crisper edges, further from the original")),
    known("Apple upscaler", Group::Sharper, 0.0, String::new),
    known("MetalFX", Group::Sharper, 0.0, String::new),
];
/// It comes last in the list, and costs more.
static NEURAL: Known = known("Neural", Group::Sharper, 40.0, String::new);

fn find(file: &str) -> Option<&'static Known> { KNOWN.iter().chain([&NEURAL]).find(|one| file.starts_with(one.start)) }

/// "a.b" and "glsl" from "a.b.glsl".
fn parts(file: &str) -> (&str, &str) {
    match file.rsplit_once('.') { Some((name, ending)) if !name.is_empty() && !ending.is_empty() && !ending.contains(' ') => (name, ending), _ => (file, "") }
}

/// Those that come with PPlay and the viewer's own. All of them are in the folder that the engine reads, which the viewer can open too.
pub struct Shaders;

impl Shaders {
    /// Not a shader, but it goes in the same list: pictures made between those of the film. Only over Apple's player.
    pub const BETWEEN_PICTURES: &'static str = "In-between frames";
    /// PPlay's own way to take noise off (PPQuiet.h). mpv has one of Anime4K's instead.
    pub const LESS_NOISE: &'static str = "Less noise";
    /// PPlay's own network for anime.
    pub const FOR_ANIME: &'static str = "ArtCNN_C4F16_Anime.glsl";

    /// What the engine has for HDR by itself, without a file.
    pub const EFFECTS: [&'static str; 3] = ["Fine detail", "Strong detail", "Smooth grain"];

    /// The one that makes lines so bold, or the natural one where the app lacks it.
    pub fn for_anime(lines: AnimeLines) -> &'static str {
        let file = Shaders::shader_for(lines);
        if Shaders::is_there(file) { file } else { Shaders::FOR_ANIME }
    }

    fn shader_for(lines: AnimeLines) -> &'static str {
        match lines {
            AnimeLines::AsDrawn => "ArtCNN_C4F16_Anime_S2.glsl",
            AnimeLines::Softer => "ArtCNN_C4F16_Anime_S1.glsl",
            AnimeLines::Natural => Shaders::FOR_ANIME,
            AnimeLines::Bolder => "ArtCNN_C4F16_Anime_B1.glsl",
            AnimeLines::Boldest => "ArtCNN_C4F16_Anime_B2.glsl",
        }
    }

    /// One of those five, and not a file of the viewer's with a name like theirs.
    pub fn is_for_anime(file: &str) -> bool { AnimeLines::ALL.into_iter().any(|lines| Shaders::shader_for(lines) == file) }

    /// Whether that network is in the app and can enlarge this film here: an ordinary one below 4K, on a neural engine.
    pub fn can_upscale_anime(film: Film) -> bool {
        PicturePlan::may_touch_film(film) && Shaders::is_there(Shaders::FOR_ANIME)
            && engine().can("Neural engine ArtCNN_C4F16_Anime", film.width, film.height, film.bits)
    }

    /// Whether that network would ever do so on this screen. A phone shows 1080p at almost its own size.
    /// - `screen`: in its own dots, the long side first.
    pub fn may_upscale_anime(film: Film, screen: Size) -> bool {
        let source = Source { width: film.width, height: film.height, ..Source::default() };
        PicturePlan::enlarges(&source, &Display { width: screen.w, height: screen.h, ..Display::default() }) > PicturePlan::ANIME_BEGINS && Shaders::can_upscale_anime(film)
    }

    pub fn folder() -> PathBuf { places::kept().join("mpv").join("shaders") }

    /// Puts ours into the folder, where the engine and the viewer look for them, and leaves what is there. Call it on another thread before the first film.
    pub fn seed() -> io::Result<()> { Shaders::seed_from(&std::env::current_exe()?.with_file_name("mpv").join("shaders")) }

    /// - `given`: the folder that came with the program. They are 14 MB, too much to carry in it.
    pub fn seed_from(given: &Path) -> io::Result<()> {
        let folder = Shaders::folder();
        fs::create_dir_all(&folder)?;
        for name in OURS {
            let path = folder.join(name);
            if path.exists() { continue }
            places::write_lightly(&path, &fs::read(given.join(name))?)?;
        }
        Ok(())
    }

    /// In reading order. Looks into the folder.
    pub fn all() -> Vec<String> {
        let found = fs::read_dir(Shaders::folder()).into_iter().flatten().flatten().filter_map(|file| file.file_name().into_string().ok());
        let mut all: Vec<String> = found.filter(|name| Shaders::is_own(name)).chain(OURS.into_iter().map(str::to_owned)).collect();
        // Those beside the natural one are behind a slider.
        all.retain(|name| Shaders::is_shader(name) && (!Shaders::is_for_anime(name) || name == Shaders::FOR_ANIME));
        all.sort_by(|one, other| order::standard_compare(one, other));
        all
    }

    /// Ours always are.
    pub fn is_there(file: &str) -> bool { !Shaders::is_own(file) || Shaders::path(file).exists() }
    pub fn path(file: &str) -> PathBuf { Shaders::folder().join(file) }
    /// The viewer added it, so they can rename and delete it.
    pub fn is_own(file: &str) -> bool { OURS.binary_search(&file).is_err() }

    /// "Anime4K Restore CNN M" from "Anime4K_Restore_CNN_M.glsl".
    pub fn name(file: &str) -> String {
        if file == Shaders::BETWEEN_PICTURES { return tr!("Smoother motion") }
        if file == Shaders::LESS_NOISE { return tr!("Less noise") }
        if Shaders::is_for_anime(file) { return tr!("Upscale anime") }
        if Shaders::is_shader(file) { parts(file).0.replace('_', " ") } else { file.to_owned() }
    }

    pub fn group(file: &str) -> Group {
        find(file).map_or_else(|| if Shaders::is_shader(file) && Shaders::is_own(file) { Group::Yours } else { Group::More }, |known| known.group)
    }

    pub fn about(file: &str) -> String { find(file).map(|known| (known.about)()).unwrap_or_default() }

    /// How much it asks of this device for a film in HD, or `None` for a file nobody measured.
    pub fn weight(files: &[impl AsRef<str>], speed: f64) -> Option<Weight> {
        if files.is_empty() { return None }
        let mut time = 0.0;
        for file in files {
            let (known, name) = (find(file.as_ref())?, parts(file.as_ref()).0);
            // The four sizes of Anime4K's networks.
            let sizes = [("_S", 0.7), ("_UL", 6.0), ("_VL", 3.0), ("_L", 1.2)];
            let size = if known.cost > 2.0 && name.starts_with("Anime4K") { sizes.iter().find(|(end, _)| name.ends_with(end)).map_or(1.0, |(_, size)| *size) } else { 1.0 };
            time += known.cost * size * 2.07;
        }
        time /= speed.max(0.05);
        Some(if time < 14.0 { Weight::Light } else if time < 29.0 { Weight::Medium } else { Weight::Heavy })
    }

    /// Why a file won't work, in words for the viewer: the reason that Apple's player can't draw it, and whether mpv can.
    pub fn problem(file: &str) -> Option<ShaderProblem> { Shaders::problem_for(engine(), file) }
    /// On another thread, which has no engine of its own.
    pub(crate) fn problem_for(engine: &dyn PictureEngine, file: &str) -> Option<ShaderProblem> {
        if Shaders::is_shader(file) { engine.problem(&Shaders::path(file)) } else { None }
    }

    pub fn need_mpv(files: &[impl AsRef<str>]) -> bool { files.iter().any(|file| Shaders::problem(file.as_ref()).is_some_and(|problem| problem.needs_mpv)) }

    /// A short name for all that is on, or `None` for nothing.
    /// - `is_anime`: for a cartoon, the switch for PPlay's network has another name.
    pub fn title(files: &[impl AsRef<str>], is_anime: bool) -> Option<String> {
        let files: Vec<&str> = files.iter().map(AsRef::as_ref).collect();
        if let Some(set) = ShaderSet::all().into_iter().find(|set| set.files == files) { return Some(set.name) }
        let main: Vec<&str> = files.iter().copied().filter(|file| !file.starts_with("Deband") && *file != Shaders::BETWEEN_PICTURES).collect();
        let Some(first) = main.first() else {
            return if files.contains(&Shaders::BETWEEN_PICTURES) { Some(tr!("Smoother motion")) } else if files.is_empty() { None } else { Some(tr!("Smooth colours")) };
        };
        if main.iter().any(|file| Shaders::is_for_anime(file)) { return Some(if is_anime { Shaders::name(Shaders::FOR_ANIME) } else { tr!("Upscale cartoon") }) }
        if main.len() == 1 && Shaders::is_own(first) { return Some(Shaders::name(first)) }
        let names: [(&str, fn() -> String); 10] = [
            ("Anime4K", || "Anime4K".into()), ("ArtCNN", || "ArtCNN".into()), ("FSRCNNX", || "FSRCNNX".into()), ("CuNNy", || "CuNNy".into()),
            ("nnedi3", || "NNEDI3".into()), ("ravu", || "RAVU".into()), ("SSim", || tr!("Sharper")), ("Apple", || tr!("Apple’s upscaler")),
            ("MetalFX", || "MetalFX".into()), ("Neural", || "Core ML".into()),
        ];
        for (start, name) in names {
            if main.iter().any(|file| file.starts_with(start) && !file.ends_with("_Chroma.glsl")) { return Some(name()) }
        }
        Some(if main.len() == 1 { Shaders::name(first) } else { tr!("%lld shaders", count = main.len()) })
    }

    // The viewer's own. What adds one reads and writes files, so it belongs on another thread than the window's.

    /// Returns the file's name in the folder.
    pub fn add_file(file: &Path) -> Result<String, Problem> {
        let name = file.file_name().unwrap_or_default().to_string_lossy();
        Shaders::add(&fs::read(file)?, &name)
    }

    /// One with a name that is taken, but with something else in it, gets a number.
    pub fn add(text: &[u8], name: &str) -> Result<String, Problem> {
        if text.len() >= 32 << 20 || !Shaders::is_shader_text(text) { return Err(Problem::NotShader) }
        let (folder, clean) = (Shaders::folder(), clean(name));
        let (start, end) = parts(&clean);
        let end = if Shaders::is_shader(&clean) { end } else { "glsl" };
        let (mut next, mut number) = (format!("{start}.{end}"), 2);
        while !Shaders::is_own(&next) || folder.join(&next).exists() {
            if fs::read(folder.join(&next)).is_ok_and(|there| there == text) { return Ok(next) }
            next = format!("{start} {number}.{end}");
            number += 1;
        }
        places::write_whole(&folder.join(&next), text)?;
        Ok(next)
    }

    /// The file itself from a link to its page on GitHub.
    pub fn link(text: &str) -> Option<Url> {
        let url = LinkParser::url(text)?;
        let parts: Vec<&str> = url.path_segments().into_iter().flatten().collect();
        if url.host_str() != Some("github.com") || parts.len() <= 4 || !matches!(parts[2], "blob" | "raw") { return Some(url) }
        address(&format!("https://raw.githubusercontent.com/{}", [&parts[..2], &parts[3..]].concat().join("/")))
    }

    pub async fn add_from_link(text: &str) -> Result<String, Problem> {
        let link = Shaders::link(text).ok_or(Problem::NotThere)?;
        let name = link.path_segments().and_then(|mut parts| parts.next_back()).map(LinkParser::decoded).unwrap_or_default();
        let answer = fetch(Ask::get(link)).await.map_err(|_| Problem::NotThere)?;
        if answer.status != 200 { return Err(Problem::NotThere) }
        blocking(move || Shaders::add(&answer.body, &name)).await
    }

    /// Returns its new name.
    pub fn rename(file: &str, name: &str) -> Result<String, Problem> {
        let clean = clean(name.trim());
        if clean.is_empty() || !Shaders::is_own(file) { return Ok(file.to_owned()) }
        let next = format!("{clean}.{}", parts(file).1);
        if next == file { return Ok(next) }
        if Shaders::is_there(&next) { return Err(Problem::NameTaken) }
        fs::rename(Shaders::path(file), Shaders::path(&next))?;
        Shaders::replace(file, Some(&next));
        Ok(next)
    }

    pub fn delete(file: &str) {
        if !Shaders::is_own(file) { return }
        let _ = fs::remove_file(Shaders::path(file));
        Shaders::replace(file, None);
    }

    /// In what is kept.
    fn replace(file: &str, next: Option<&str>) {
        let changed = |files: Vec<String>| -> Vec<String> {
            files.into_iter().filter_map(|one| if one == file { next.map(str::to_owned) } else { Some(one) }).collect()
        };
        PictureSettings::set_shaders(changed(PictureSettings::shaders()));
        let sets = ShaderSet::saved().into_iter().map(|set| ShaderSet { files: changed(set.files), ..set }).filter(|set| !set.files.is_empty());
        ShaderSet::set_saved(&sets.collect::<Vec<_>>());
    }

    pub fn is_shader_text(text: &[u8]) -> bool { const MARK: &[u8] = b"//!HOOK"; text.windows(MARK.len()).any(|part| part == MARK) }
    pub fn is_shader(name: &str) -> bool { let ending = parts(name).1; ending.eq_ignore_ascii_case("glsl") || ending.eq_ignore_ascii_case("hook") }
}

/// Windows has more letters than a slash that no file's name can have.
fn clean(name: &str) -> String { name.replace(['/', '\\', ':', '*', '?', '"', '<', '>', '|'], "-") }

/// Shaders that belong together, in the order they run.
#[derive(Serialize, Deserialize, Clone, Debug, Default, PartialEq)]
pub struct ShaderSet { pub id: String, pub name: String, pub files: Vec<String> }

impl ShaderSet {
    pub fn is_own(&self) -> bool { !self.id.starts_with("pplay.") }

    /// The second network enlarges what the first restored. The largest of that kind takes twice the time of the one below it, for
    /// a picture that is the same to the eye and no closer to the original, so Max only has the largest of the first.
    /// - `size`: from 0 to 3, each with more detail and more work.
    pub(super) fn anime_names(size: usize, soft: bool) -> Vec<&'static str> {
        let size = size.min(3);
        let first = match (size, soft) {
            (0, false) => "Anime4K_Restore_CNN_M.glsl",
            (1, false) => "Anime4K_Restore_CNN_L.glsl",
            (2, false) => "Anime4K_Restore_CNN_VL.glsl",
            (_, false) => "Anime4K_Restore_CNN_UL.glsl",
            (0, true) => "Anime4K_Restore_CNN_Soft_M.glsl",
            (1, true) => "Anime4K_Restore_CNN_Soft_L.glsl",
            (2, true) => "Anime4K_Restore_CNN_Soft_VL.glsl",
            (_, true) => "Anime4K_Restore_CNN_Soft_UL.glsl",
        };
        let second = ["Anime4K_Upscale_CNN_x2_M.glsl", "Anime4K_Upscale_CNN_x2_L.glsl", "Anime4K_Upscale_CNN_x2_VL.glsl", "Anime4K_Upscale_CNN_x2_VL.glsl"][size];
        let mut names = vec!["Anime4K_Clamp_Highlights.glsl", first, second, "Anime4K_AutoDownscalePre_x2.glsl", "Anime4K_AutoDownscalePre_x4.glsl"];
        if size < 2 { names.push(if size == 1 { "Anime4K_Upscale_CNN_x2_M.glsl" } else { "Anime4K_Upscale_CNN_x2_S.glsl" }) }
        names
    }

    pub fn anime_4k(size: usize, soft: bool) -> Vec<String> { ShaderSet::anime_names(size, soft).into_iter().map(str::to_owned).collect() }

    /// What was kept when Max had both of the largest networks is Max still.
    pub fn today(files: Vec<String>) -> Vec<String> {
        const LARGEST: &str = "Anime4K_Upscale_CNN_x2_UL.glsl";
        if !files.iter().any(|file| file == LARGEST) { return files }
        let max: Vec<&str> = files.iter().map(|file| if file == LARGEST { "Anime4K_Upscale_CNN_x2_VL.glsl" } else { file }).collect();
        for soft in [false, true] { if ShaderSet::anime_names(3, soft) == max { return ShaderSet::anime_4k(3, soft) } }
        files
    }

    pub fn sizes() -> [String; 4] { [tr!("Fast"), tr!("Fine"), tr!("Detail"), tr!("Max")] }

    pub fn ready() -> Vec<ShaderSet> {
        let set = |id: &str, name: String, files: &[&str]| ShaderSet { id: id.to_owned(), name, files: files.iter().map(|file| (*file).to_owned()).collect() };
        let mut all = vec![
            set("pplay.film", tr!("Films, sharp"), &["FSRCNNX_x2_16-0-4-1.glsl"]),
            set("pplay.light", tr!("Films, with little work"), &["ravu-zoom-ar-r3.glsl"]),
            set("pplay.anime", tr!("Anime, true to the original"), &["ArtCNN_C4F16_DS.glsl", "CfL_Prediction.glsl"]),
        ];
        for (size, name) in ShaderSet::sizes().into_iter().enumerate() {
            all.push(set(&format!("pplay.anime4k.{size}"), format!("Anime4K {name}"), &ShaderSet::anime_names(size, false)));
            all.push(set(&format!("pplay.anime4k.{size}.soft"), tr!("Anime4K %@, softer lines", name), &ShaderSet::anime_names(size, true)));
        }
        all
    }

    const KEY: &'static str = "ShaderSets";

    /// The viewer's.
    pub fn saved() -> Vec<ShaderSet> {
        let example = ShaderSet { files: vec![String::new()], ..ShaderSet::default() };
        Settings::with(ShaderSet::KEY, |value| Saved::list(value.and_then(|value| value.as_data()), &example, &["id", "files"]).0)
    }
    pub fn set_saved(sets: &[ShaderSet]) { Settings::set_json(ShaderSet::KEY, &sets) }

    pub fn all() -> Vec<ShaderSet> { [ShaderSet::saved(), ShaderSet::ready()].concat() }

    pub fn save(files: &[String], name: &str) {
        let clean = name.trim();
        if clean.is_empty() || files.is_empty() { return }
        let mut sets = ShaderSet::saved();
        sets.retain(|set| set.name != clean);
        // One higher than any that was given, so each is there once.
        let id = 1 + sets.iter().filter_map(|set| set.id.strip_prefix("own.")?.parse::<u64>().ok()).max().unwrap_or(0);
        sets.push(ShaderSet { id: format!("own.{id}"), name: clean.to_owned(), files: files.to_vec() });
        ShaderSet::set_saved(&sets);
    }

    /// The same shaders with less work, the lightest first and these last, for a player that falls back when it has no time.
    pub fn ladder(files: &[String]) -> Vec<Vec<String>> {
        for soft in [false, true] {
            if let Some(size) = (0..4).find(|size| ShaderSet::anime_names(*size, soft) == files) { return (0..=size).map(|size| ShaderSet::anime_4k(size, soft)).collect() }
        }
        let lighter: Vec<String> = files.iter().map(|file| {
            for (heavy, light) in [("ArtCNN_C4F32", "ArtCNN_C4F16"), ("CuNNy-8x32", "CuNNy-4x16"), ("nns128", "nns64")] {
                if file.contains(heavy) && !file.contains("_Chroma") { return file.replace(heavy, light) }
            }
            file.clone()
        }).collect();
        if lighter == files { vec![lighter] } else { vec![lighter, files.to_vec()] }
    }
}
