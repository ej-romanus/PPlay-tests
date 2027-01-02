//! The shaders in use and all others to pick from. The same in the player, for one film, and in Settings, for all of them.

use crate::player::look::{Group, PictureDisplay, Problem, ShaderProblem, ShaderSet, ShaderTrial, Shaders, Weight};
use pplay_base::signal::Bind;
use pplay_base::{Signal, TaskSlot, blocking, spawn, tr};
use rustc_hash::FxHashMap;
use std::path::PathBuf;
use std::rc::Rc;

/// One line to pick.
#[derive(Clone, Debug, PartialEq)]
pub struct ShaderRow { pub name: String, pub about: String, pub files: Vec<String>, pub is_on: bool, pub weight: Option<Weight> }

pub struct ShaderLibrary {
    picked: Bind<Vec<String>>,
    /// Of the film that plays, or `None` in Settings.
    is_hdr: Option<bool>,
    speed: f64,
    pub files: Signal<Vec<String>>,
    /// Only the viewer's own can have any.
    pub problems: Signal<FxHashMap<String, ShaderProblem>>,
    pub sets: Signal<Vec<ShaderSet>>,
    pub search: Signal<String>,
    pub is_soft: Signal<bool>,
    pub is_loading: Signal<bool>,
    /// What went wrong, to be told once.
    pub note: Signal<Option<String>>,
    loading: TaskSlot,
}

impl ShaderLibrary {
    pub fn new(picked: Bind<Vec<String>>, is_hdr: Option<bool>) -> Rc<ShaderLibrary> {
        let library = Rc::new(ShaderLibrary {
            picked, is_hdr, speed: PictureDisplay::now().speed, files: Signal::default(), problems: Signal::default(), sets: Signal::new(ShaderSet::saved()),
            search: Signal::default(), is_soft: Signal::default(), is_loading: Signal::default(), note: Signal::default(), loading: TaskSlot::new(),
        });
        library.is_soft.set(library.picked.get().iter().any(|file| file.contains("_Soft_")));
        library.load();
        library
    }

    /// Reading the folder and many files takes a moment.
    fn load(self: &Rc<Self>) {
        let (this, engine) = (Rc::downgrade(self), crate::player::look::engine());
        self.loading.start(async move {
            let (files, problems) = blocking(move || {
                let files = Shaders::all();
                let problems = files.iter().filter(|file| Shaders::is_own(file)).filter_map(|file| Some((file.clone(), Shaders::problem_for(engine, file)?))).collect();
                (files, problems)
            }).await;
            let Some(this) = this.upgrade() else { return };
            this.files.set(files);
            this.problems.put(problems);
            this.sets.set(ShaderSet::saved());
        });
    }

    // What is shown

    /// What a search finds has to show above the keyboard, so nothing else is there then.
    pub fn is_searching(&self) -> bool { self.search.with(|text| !text.is_empty()) }

    fn matches(&self, file: &str) -> bool {
        self.search.with(|text| {
            let text = text.to_lowercase();
            text.is_empty() || Shaders::name(file).to_lowercase().contains(&text) || Shaders::about(file).to_lowercase().contains(&text)
        })
    }

    /// The files of each group that fit the search, without the empty ones.
    pub fn groups(&self) -> Vec<(Group, Vec<String>)> {
        self.files.with(|files| {
            let found: Vec<&String> = files.iter().filter(|file| self.matches(file)).collect();
            let of = |group: Group| found.iter().filter(|file| Shaders::group(file) == group).map(|file| (*file).clone()).collect::<Vec<_>>();
            Group::ALL.iter().map(|group| (*group, of(*group))).filter(|(_, files)| !files.is_empty()).collect()
        })
    }

    pub fn finds_nothing(&self) -> bool { self.is_searching() && self.files.with(|files| !files.iter().any(|file| self.matches(file))) }

    fn row(&self, name: String, about: String, files: Vec<String>, is_on: bool) -> ShaderRow {
        let weight = Shaders::weight(&files, self.speed);
        ShaderRow { name, about, files, is_on, weight }
    }

    fn set_row(&self, set: &ShaderSet) -> ShaderRow {
        let about: Vec<String> = set.files.iter().map(|file| Shaders::name(file)).collect();
        self.row(set.name.clone(), about.join(", "), set.files.clone(), self.picked.get() == set.files)
    }

    /// "Your sets". Each can be deleted.
    pub fn own_sets(&self) -> Vec<ShaderRow> { self.sets.with(|sets| sets.iter().map(|set| self.set_row(set)).collect()) }
    /// "Ready to use", above the sizes of Anime4K.
    pub fn ready(&self) -> Vec<ShaderRow> { ShaderSet::ready().iter().filter(|set| !set.id.starts_with("pplay.anime4k")).map(|set| self.set_row(set)).collect() }

    /// The sizes of Anime4K, and which of them is on.
    pub fn sizes(&self) -> Vec<(String, bool)> {
        let (soft, picked) = (self.is_soft.get(), self.picked.get());
        ShaderSet::sizes().into_iter().enumerate().map(|(size, name)| (name, picked == ShaderSet::anime_4k(size, soft))).collect()
    }
    /// What came of the last test on this device.
    pub fn last_test() -> Option<String> {
        ShaderTrial::last().map(|size| tr!("%@ was the most this device kept up with when you tested it.", ShaderSet::sizes()[size]))
    }

    /// "Only for HDR". In Settings they are there, too.
    pub fn for_hdr(&self) -> Vec<ShaderRow> {
        if self.is_hdr == Some(false) { return Vec::new() }
        let picked = self.picked.get();
        Shaders::EFFECTS.iter().map(|effect| {
            let about = match *effect {
                "Fine detail" => tr!("Brings out fine texture"),
                "Strong detail" => tr!("The same, twice as strong"),
                _ => tr!("Softens grain and noise"),
            };
            self.row((*effect).to_owned(), about, Vec::new(), picked.iter().any(|one| one == effect))
        }).collect()
    }

    pub fn line(&self, file: &str) -> ShaderRow {
        let problem = self.problems.with(|problems| problems.get(file).map(|problem| if problem.needs_mpv { tr!("Only in mpv. %@", problem.words) } else { problem.words.clone() }));
        self.row(Shaders::name(file), problem.unwrap_or_else(|| Shaders::about(file)), vec![file.to_owned()], self.picked.get().iter().any(|one| one == file))
    }

    /// A set of its own can be made of what is picked, unless there is one already.
    pub fn can_save(&self) -> bool {
        let picked = self.picked.get();
        !self.sets.with(|sets| sets.iter().any(|set| set.files == picked)) && !ShaderSet::ready().iter().any(|set| set.files == picked)
    }

    // What happens

    /// All of these, or none if they are picked already.
    pub fn use_files(&self, files: &[String]) { self.picked.set(if self.picked.get() == files { Vec::new() } else { files.to_vec() }) }
    pub fn use_effect(&self, effect: &str) { self.use_files(&[effect.to_owned()]) }
    pub fn use_size(&self, size: usize) { self.use_files(&ShaderSet::anime_4k(size, self.is_soft.peek())) }

    /// The size that is picked goes along.
    pub fn set_soft(&self, on: bool) {
        let (picked, before) = (self.picked.get(), self.is_soft.peek());
        let size = (0..ShaderSet::sizes().len()).find(|size| ShaderSet::anime_4k(*size, before) == picked);
        self.is_soft.set(on);
        if let Some(size) = size { self.picked.set(ShaderSet::anime_4k(size, on)) }
    }

    /// One more, or one less.
    pub fn toggle(&self, file: &str) {
        let picked = self.picked.get();
        if picked.iter().any(|one| one == file) { self.take_out(file) } else { self.picked.set(with(picked, file)) }
    }

    pub fn take_out(&self, file: &str) { self.picked.set(self.picked.get().into_iter().filter(|one| one != file).collect()) }
    pub fn take_all_out(&self) { self.picked.set(Vec::new()) }

    /// They run in this order.
    pub fn place(&self, file: &str, place: usize) {
        let mut next = self.picked.get();
        if !next.iter().any(|one| one == file) { return }
        next.retain(|one| one != file);
        next.insert(place.min(next.len()), file.to_owned());
        self.picked.set(next);
    }

    pub fn save(&self, name: &str) {
        ShaderSet::save(&self.picked.get(), name);
        self.sets.set(ShaderSet::saved());
    }

    pub fn delete_set(&self, id: &str) {
        let mut sets = ShaderSet::saved();
        sets.retain(|set| set.id != id);
        ShaderSet::set_saved(&sets);
        self.sets.set(sets);
    }

    /// From files that the viewer picked. Where one can't be added, the rest stays out too.
    pub fn add(self: &Rc<Self>, files: Vec<PathBuf>) {
        let this = self.clone();
        spawn(async move {
            for file in files {
                match blocking(move || Shaders::add_file(&file)).await {
                    Ok(file) => this.added(file).await,
                    Err(problem) => return this.note.set(Some(problem.words())),
                }
            }
        });
    }

    pub fn fetch(self: &Rc<Self>, link: String) {
        self.is_loading.set(true);
        let this = self.clone();
        spawn(async move {
            let answer = Shaders::add_from_link(&link).await;
            this.is_loading.set(false);
            match answer { Ok(file) => this.added(file).await, Err(problem) => this.note.set(Some(problem.words())) }
        });
    }

    async fn added(&self, file: String) {
        let (engine, name) = (crate::player::look::engine(), file.clone());
        let (files, problem) = blocking(move || (Shaders::all(), Shaders::problem_for(engine, &name))).await;
        self.files.set(files);
        self.know(&file, problem.clone());
        // One that no player can use would only be in the way.
        match problem {
            Some(problem) if !problem.needs_mpv => self.note.set(Some(tr!("%@ can’t be used. %@", Shaders::name(&file), problem.words))),
            _ => {
                let picked = self.picked.get();
                if !picked.contains(&file) { self.picked.set(with(picked, &file)) }
            }
        }
    }

    fn know(&self, file: &str, problem: Option<ShaderProblem>) {
        self.problems.update(|problems| match problem { Some(problem) => { problems.insert(file.to_owned(), problem); } None => { problems.remove(file); } });
    }

    pub fn rename(self: &Rc<Self>, file: String, name: String) {
        let next: Result<String, Problem> = Shaders::rename(&file, &name);
        match next {
            Ok(next) => {
                self.picked.set(self.picked.get().into_iter().map(|one| if one == file { next.clone() } else { one }).collect());
                self.load();
            }
            Err(problem) => self.note.set(Some(problem.words())),
        }
    }

    pub fn delete(self: &Rc<Self>, file: &str) {
        self.take_out(file);
        Shaders::delete(file);
        self.load();
    }
}

/// One of the engine's own effects for HDR runs alone.
fn with(picked: Vec<String>, file: &str) -> Vec<String> {
    let mut next: Vec<String> = picked.into_iter().filter(|one| !Shaders::EFFECTS.contains(&one.as_str())).collect();
    next.push(file.to_owned());
    next
}
