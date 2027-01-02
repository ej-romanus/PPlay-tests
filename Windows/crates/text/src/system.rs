//! The system's fonts. Looking for them takes up to 40 milliseconds, so it happens on a thread of its own, which then sleeps until someone
//! asks again. Whoever asks waits for the answer, which then is kept: that is a few dozen microseconds, once for each font.

use std::sync::OnceLock;
use std::sync::mpsc::{Sender, channel, sync_channel};

use fontique::{Attributes, Collection, CollectionOptions, FallbackKey, FamilyId, GenericFamily, Language, Query, QueryFont, QueryStatus, Script, SourceCache};
use rustc_hash::FxHashSet;

/// For signs, and for what the system has no advice for. Those that Windows comes with, then some that are common on Linux.
const OTHERS: [&str; 34] = [
    "Segoe UI", "Segoe UI Symbol", "Segoe UI Emoji", "Segoe UI Historic", "Cambria Math", "Microsoft YaHei", "Yu Gothic", "Malgun Gothic", "Microsoft JhengHei", "Nirmala UI", "Leelawadee UI",
    "Ebrima", "Gadugi", "Sylfaen", "Javanese Text", "Myanmar Text", "Mongolian Baiti", "Microsoft Himalaya", "Microsoft Tai Le", "Microsoft New Tai Lue", "Microsoft PhagsPa", "Microsoft Yi Baiti",
    "MV Boli", "SimSun", "SimSun-ExtB", "Tahoma", "Inter", "DejaVu Sans", "Noto Sans", "Noto Sans Symbols2", "WenQuanYi Zen Hei", "FreeSans", "FreeSerif", "Noto Color Emoji",
];
const EMOJI: [&str; 2] = ["Segoe UI Emoji", "Noto Color Emoji"];

/// A font, and what it is like itself, which may not be what was wished for.
pub struct Found { pub font: QueryFont, pub weight: f32, pub has_weights: bool }

/// The font of a family that is nearest to what is wished for.
pub fn find(collection: &mut Collection, sources: &mut SourceCache, family: FamilyId, wish: Attributes) -> Option<Found> {
    let mut found: Option<QueryFont> = None;
    let mut query: Query = collection.query(sources);
    query.set_families([family]);
    query.set_attributes(wish);
    query.matches_with(|font| if font.charmap().is_some() { found = Some(font.clone()); QueryStatus::Stop } else { QueryStatus::Continue });
    drop(query);
    let font = found?;
    let family = collection.family(family)?;
    let about = family.fonts().get(font.family.1)?;
    Some(Found { weight: about.weight().value(), has_weights: about.has_weight_axis(), font })
}

pub struct System { collection: Collection, sources: SourceCache, others: Vec<FamilyId>, emoji: Vec<FamilyId> }

impl System {
    fn new() -> System {
        let mut collection = Collection::new(CollectionOptions { shared: false, system_fonts: true });
        let others = OTHERS.iter().filter_map(|name| collection.family_id(name)).collect();
        let mut emoji: Vec<FamilyId> = EMOJI.iter().filter_map(|name| collection.family_id(name)).collect();
        emoji.extend(collection.generic_families(GenericFamily::Emoji));
        System { collection, sources: SourceCache::default(), others, emoji }
    }

    pub fn load(&mut self, family: FamilyId, wish: Attributes) -> Option<Found> { find(&mut self.collection, &mut self.sources, family, wish) }

    /// The first of some families that there is.
    pub fn first(&mut self, names: &[&str], wish: Attributes) -> Option<Found> {
        names.iter().find_map(|name| { let family = self.collection.family_id(name)?; self.load(family, wish) })
    }

    /// The first of some families, or what the system takes for something like it, or any font at all.
    pub fn any(&mut self, names: &[&str], generic: GenericFamily, wish: Attributes) -> Option<Found> {
        self.first(names, wish).or_else(|| {
            let mut rest: Vec<FamilyId> = self.collection.generic_families(generic).collect();
            rest.extend(self.collection.generic_families(GenericFamily::SansSerif));
            rest.extend(self.collection.family_ids());
            rest.into_iter().find_map(|family| self.load(family, wish))
        })
    }

    /// Where the letters of a script come from, the best first. Without one: where emoji do.
    pub fn families(&mut self, script: Option<Script>, language: Option<Language>) -> Vec<FamilyId> {
        let Some(script) = script else { return self.emoji.clone() };
        let mut families: Vec<FamilyId> = self.collection.fallback_families(FallbackKey::new(script, language.as_ref())).collect();
        families.extend_from_slice(&self.others);
        let mut seen = FxHashSet::default();
        families.retain(|family| seen.insert(*family));
        families
    }
}

type Work = Box<dyn FnOnce(&mut System) + Send>;

fn worker() -> Option<&'static Sender<Work>> {
    static WORKER: OnceLock<Option<Sender<Work>>> = OnceLock::new();
    WORKER.get_or_init(|| {
        let (sender, receiver) = channel::<Work>();
        let run = move || { let mut system = System::new(); while let Ok(work) = receiver.recv() { work(&mut system) } };
        std::thread::Builder::new().name("System fonts".into()).spawn(run).inspect_err(|error| log::error!("No thread for the system's fonts: {error}")).ok().map(|_| sender)
    }).as_ref()
}

/// Asks the thread and waits for what it says.
pub fn ask<T: Send + 'static>(work: impl FnOnce(&mut System) -> Option<T> + Send + 'static) -> Option<T> {
    let (sender, receiver) = sync_channel(1);
    worker()?.send(Box::new(move |system| { let _ = sender.send(work(system)); })).ok()?;
    receiver.recv().ok()?
}

/// Begins to look for the fonts, and opens those that are needed most. Nobody waits for it.
pub fn prepare() {
    let Some(worker) = worker() else { return };
    let _ = worker.send(Box::new(|system| {
        let most: Vec<FamilyId> = system.emoji.iter().take(1).chain(system.others.iter().take(2)).copied().collect();
        for family in most { system.load(family, Attributes::default()); }
    }));
}
