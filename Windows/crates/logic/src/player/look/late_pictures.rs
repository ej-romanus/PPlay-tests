//! Counts the pictures of the film that didn't come in time.

use super::PictureLoad;
use pplay_base::Date;

/// Apart for each of the player's panels and for the time without one. A film that stutters on somebody's computer then says in PlayerLog when it does.
/// It says nothing about a stretch in which none was late.
#[derive(Default)]
pub struct LatePictures { stretch: Option<Stretch> }

struct Stretch { name: String, since: Date, skipped: i64, late: i64, changes: i64 }

impl LatePictures {
    /// What to note about the stretch that ends now. `None` for the name when nothing follows it.
    pub fn begins(&mut self, name: Option<&str>, load: Option<&PictureLoad>, now: Date) -> Option<String> {
        let next = name.map(|name| {
            let (skipped, late, changes) = load.map_or((0, 0, 0), |load| (load.skipped, load.late, load.changes));
            Stretch { name: name.to_owned(), since: now, skipped, late, changes }
        });
        let stretch = std::mem::replace(&mut self.stretch, next)?;
        let load = load?;
        // It counts from nothing again when other shaders were chosen meanwhile.
        let since = |now: i64, then: i64| now - if now < then { 0 } else { then };
        let (skipped, late) = (since(load.skipped, stretch.skipped), since(load.late, stretch.late));
        if skipped + late <= 0 { return None }
        // What was made ahead is gone then, so some are late for that alone.
        let changes = since(load.changes, stretch.changes);
        let changed = if changes > 0 { format!(", shaders changed {changes} times") } else { String::new() };
        let share = if load.uses_neural_engine { format!(", neural engine {}%", (load.engine_share * 100.0).round() as i64) } else { String::new() };
        Some(format!("Late pictures, {}, {} s: {skipped} skipped and {late} late, shaders {} of {} ms{share}{changed}", stretch.name,
                     (now - stretch.since) as i64, load.milliseconds.round() as i64, load.limit as i64))
    }
}
