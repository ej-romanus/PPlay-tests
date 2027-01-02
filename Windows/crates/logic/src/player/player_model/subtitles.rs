//! Which sound and subtitles play, and where their lines come.

use super::*;
use crate::player::SubtitleKind;
use crate::player::look::SubtitleLook;
use crate::player::tracks::{
    FitAnswer, FitClues, FitPlan, FitState, FitsSubtitles, Heard, OnlineSubtitle, Spoken, SubtitlePlaces, SubtitleSearch, SubtitleTiming, TrackKind, TrackLabel,
    TrackOrder,
};
use pplay_base::dates;
use std::collections::BTreeMap;
use std::path::Path;
use std::sync::Arc;

fn labels(tracks: &[PlayerTrack]) -> Vec<TrackLabel> { tracks.iter().map(|track| track.label.clone()).collect() }

/// In words that find it in the next episode, too.
fn label_of(id: i64, all: &[PlayerTrack]) -> Option<TrackLabel> {
    let place = all.iter().position(|track| track.id == id)?;
    Some(all[place].label.chosen(place, &labels(all)))
}

impl PlayerModel {
    fn chooses_subtitles(&self) -> bool { self.choices.peek_with(|choices| choices.subtitles.is_some()) }

    /// The viewer chose it, so the title stays with it.
    pub fn select_audio(&self, id: i64) {
        self.choices.update(|choices| choices.audio = Some(id));
        if let Some(label) = self.audio.peek_with(|all| label_of(id, all)) { self.wishes.keep_sound(label) }
        self.with_backend(|backend| backend.select_audio(id));
    }

    /// The same for subtitles. 0 turns them off.
    pub fn select_subtitles(&self, id: i64) {
        self.wants_added.replace(None);
        self.choices.update(|choices| {
            choices.subtitles = Some(id);
            if id == 0 { choices.second_subtitles = Some(0) }
        });
        self.lent_over.set(None);
        self.lends_again.set(false);
        if id == 0 { self.wishes.keep_subtitles(None) } else if let Some(mut label) = self.subtitles.peek_with(|all| label_of(id, all)) {
            if label.addon.as_deref() == Some(OnlineSubtitle::SITE) { label.address = self.file_of(id).map(|file| file.url.to_string()) }
            self.wishes.keep_subtitles(Some(label));
        }
        self.with_backend(|backend| backend.select_subtitles(id));
    }

    /// Add-ons found these. The first that fits is shown if the film has none that the viewer can read, or if they chose such ones in an episode before.
    pub fn offer(&self, found: Vec<PlayerSubtitle>) {
        let mut known: FxHashSet<Url> = self.files().into_iter().map(|file| file.url).collect();
        let new: Vec<_> = found.into_iter().filter(|one| known.insert(one.url.clone())).collect();
        if new.is_empty() { return }
        self.choices.update(|choices| choices.added_subtitles.extend_from_slice(&new));
        self.has_new_subtitles.set(true);
        self.with_backend(|backend| backend.add_subtitles(&new));
    }

    /// Call it when the player has told of its tracks.
    pub(super) fn look_at_new_subtitles(&self) {
        let all = self.subtitles.peek();
        if !self.has_new_subtitles.get() || !self.is_ready_now() || all.is_empty() { return }
        self.has_new_subtitles.set(false);
        if self.chooses_subtitles() || self.lent_over.get().is_some() { return }
        let (shown, missing) = (all.iter().find(|track| track.selected), self.missing.borrow().clone());
        let there: Vec<&PlayerTrack> = all.iter().filter(|track| !missing.contains(&track.id)).collect();
        let (wish, names) = (self.wishes.now(), there.iter().map(|track| track.label.clone()).collect::<Vec<_>>());
        let Some(found) = wish.subtitles_among(&names, &self.heard_language()).map(|place| there[place]) else { return };
        let is_better = shown.is_none_or(|shown| shown.id != found.id && (shown.label.kind == TrackKind::Signs || wish.is_choice(&found.label, &shown.label)));
        if !is_better { return }
        let kept = wish.kept.subtitles.as_ref();
        let takes_closest = kept.is_none_or(|kept| kept.addon.as_deref() == Some(OnlineSubtitle::SITE));
        let id = if takes_closest { self.closest(found, &all).id } else { found.id };
        self.with_backend(|backend| backend.select_subtitles(id));
    }

    // Subtitles that nobody asked for

    /// Whether to ask the internet: the film has none in the viewer's language, or they picked some from there before.
    pub fn seeks_subtitles(&self) -> bool {
        if self.phase.with(|phase| *phase != Phase::Ready) || self.choices.with(|choices| choices.subtitles.is_some()) { return false }
        let wish = self.wishes.now();
        let Some(language) = wish.reads(&self.heard()) else { return false };
        if wish.kept.subtitles.as_ref().is_some_and(|kept| kept.addon.as_deref() == Some(OnlineSubtitle::SITE)) { return true }
        wish.finds_missing && !self.subtitles.with(|all| all.iter().any(|track| !track.label.is_added && track.label.language == language && track.label.has_dialogue()))
    }

    /// What the internet has for this film.
    pub fn knows(&self, found: Vec<FoundSubtitle>) {
        let mut matches = FxHashMap::default();
        for one in &found { matches.entry(one.id().clone()).or_insert(one.fits); }
        self.matches.replace(matches);
        self.online.replace(found);
        self.use_online();
    }

    /// Call it when the player has told of its tracks, too. Nothing changes that the viewer chose, or that they have begun to read.
    pub(super) fn use_online(&self) {
        if self.online.borrow().is_empty() || !self.is_ready_now() || self.chooses_subtitles() || self.lent_over.get().is_some() { return }
        let (wish, all) = (self.wishes.now(), self.subtitles.peek());
        let Some(language) = wish.reads(&self.heard_language()).map(str::to_owned) else { return };
        let best = |variant: Option<&str>, for_deaf: bool, address: Option<&str>| {
            let best = SubtitleSearch::best(&self.online.borrow(), &language, variant, for_deaf, address);
            self.offer(best);
        };
        if let Some(kept) = &wish.kept.subtitles {
            if kept.addon.as_deref() == Some(OnlineSubtitle::SITE) { best(kept.variant.as_deref(), kept.kind == TrackKind::Deaf, kept.address.as_deref()) }
            return;
        }
        if !wish.finds_missing { return }
        if !all.iter().any(|track| track.label.language == language && track.label.has_dialogue()) { return best(wish.subtitle_variant, wish.wants_sounds, None) }
        if (self.time.peek() - self.ready_at.get()).abs() >= 8.0 { return }
        let Some(shown) = all.iter().find(|track| track.selected).filter(|shown| shown.label.addon.is_some()) else { return };
        let best = self.closest(shown, &all);
        if best.id != shown.id { self.with_backend(|backend| backend.select_subtitles(best.id)) }
    }

    /// Of files that say the same about themselves, the one that was made for this copy of the film, as far as anyone knows. What was picked for this film
    /// before goes first.
    fn closest<'a>(&self, track: &'a PlayerTrack, all: &'a [PlayerTrack]) -> &'a PlayerTrack {
        let matches = self.matches.borrow();
        if track.label.addon.is_none() || matches.is_empty() { return track }
        let (files, address, missing) = (self.files(), self.wishes.now().kept.subtitles.and_then(|kept| kept.address), self.missing.borrow());
        let first = all.len() as i64 - files.len() as i64;
        let rank = |one: &PlayerTrack| {
            let Some(file) = usize::try_from(one.id - first - 1).ok().and_then(|place| files.get(place)) else { return 0 };
            if address.as_deref() == Some(file.url.as_str()) { 100 } else { matches.get(&file.url).copied().unwrap_or(SubtitleMatch::Unknown) as i64 }
        };
        let (mut best, mut most) = (track, rank(track).max(SubtitleMatch::Unknown as i64));
        for one in all.iter().filter(|one| one.label.addon.is_some() && !missing.contains(&one.id)) {
            if (&one.label.language, one.label.kind, &one.label.variant) != (&track.label.language, track.label.kind, &track.label.variant) { continue }
            let rank = rank(one);
            if rank > most { (best, most) = (one, rank) }
        }
        best
    }

    /// The film speaks a language that the viewer most likely doesn't know, and has nothing for them to read. Said once.
    /// - `others`: opens the list of what the internet has.
    pub fn tell_of_missing_subtitles(&self, others: impl Fn() + 'static) {
        let (wish, heard) = (self.wishes.now(), self.heard_language());
        if self.has_told_of_missing.get() || !self.is_ready_now() || !self.showing.peek() || self.subtitles.peek_with(|all| all.iter().any(|track| track.selected))
            || self.choices.peek_with(|choices| choices.audio.is_some()) || self.chooses_subtitles() || wish.kept.sound.is_some() || wish.reads(&heard).is_none()
            || heard.is_empty() || wish.sound.as_deref() == Some(heard.as_str()) || heard == wish.subtitles { return }
        let Some(language) = Spoken::name(&wish.subtitles) else { return };
        self.has_told_of_missing.set(true);
        let words = tr!("No subtitles in %@ for this film.", language);
        let audio = self.audio.peek();
        let dub = wish.dub_among(&labels(&audio)).map(|place| &audio[place]);
        if let Some((name, id)) = dub.and_then(|dub| Some((Spoken::name_of(&dub.label.language, dub.label.variant.as_deref())?, dub.id))) {
            // For this film only: with subtitles they would rather hear the original.
            let me = self.me.clone();
            self.say_with(words, tr!("Play in %@", name), Some(Rc::new(move || {
                let Some(model) = me.upgrade() else { return };
                model.choices.update(|choices| choices.audio = Some(id));
                model.with_backend(|backend| backend.select_audio(id));
            })));
        } else { self.say_with(words, tr!("Look for others"), Some(Rc::new(others))) }
        self.tells_of_missing.set(true);
    }

    /// Add-ons list files that are gone. Another in the same language takes the place of one, and the viewer only hears of it if they had picked that one, or
    /// if there is no other.
    pub(super) fn replace_missing(&self, id: i64, second: bool) {
        self.missing.borrow_mut().insert(id);
        let (all, missing) = (self.subtitles.peek(), self.missing.borrow().clone());
        let lost = all.iter().find(|track| track.id == id).map(|track| track.label.clone());
        if second {
            // Its line stands for a language and not for a file, so another does as well.
            let lost = lost.filter(|lost| !self.has_replaced_second.get() && lost.addon.is_some());
            let next = lost.and_then(|lost| all.iter().find(|track| {
                track.label.addon.is_some() && !track.selected && !missing.contains(&track.id) && track.label.language == lost.language && track.label.has_dialogue()
            }));
            if next.is_some() { self.has_replaced_second.set(true) }
            let next_id = next.map_or(0, |next| next.id);
            self.choices.update(|choices| choices.second_subtitles = Some(next_id));
            self.with_backend(|backend| backend.select_second_subtitles(next_id));
            if next.is_none() { self.say(tr!("The second subtitles can’t be loaded.")) }
            return;
        }
        let (lost, is_picked) = (lost.unwrap_or_default(), self.choices.peek_with(|choices| choices.subtitles == Some(id)));
        // If three are missing, their server is probably down.
        let fits = |track: &&PlayerTrack| if missing.contains(&track.id) { 0 } else { lost.fit(&track.label) };
        let best = if missing.len() < 3 { all.iter().map(|track| fits(&track)).max().filter(|best| *best > 0) } else { None };
        let Some(next) = best.and_then(|best| all.iter().find(|track| fits(track) == best)) else {
            let before = self.lent_over.take().filter(|before| !missing.contains(before));
            self.with_backend(|backend| backend.select_subtitles(before.unwrap_or(0)));
            return self.say(tr!("The subtitles can’t be loaded."));
        };
        let id = self.closest(next, &all).id;
        if is_picked { self.choices.update(|choices| choices.subtitles = Some(id)) }
        self.with_backend(|backend| backend.select_subtitles(id));
        if is_picked { self.say(tr!("Those subtitles can’t be loaded, so these are others in the same language.")) }
    }

    /// The language of the sound that plays.
    pub fn heard(&self) -> String { self.audio.with(|all| language_of(all)) }
    fn heard_language(&self) -> String { self.audio.peek_with(|all| language_of(all)) }

    // The order of the lists

    /// - `starts_at_chosen`: see `TrackOrder::of_subtitles`.
    pub fn order_of_subtitles(&self, starts_at_chosen: bool) -> Vec<i64> {
        let wished = self.wishes.now().subtitles;
        self.subtitles.with(|all| TrackOrder::of_subtitles(all, starts_at_chosen, &wished, &self.heard()))
    }
    pub fn order_of_sounds(&self) -> Vec<i64> {
        let wished = self.wishes.now().sound;
        self.audio.with(|all| TrackOrder::of_sounds(all, &self.heard(), wished.as_deref()))
    }

    /// The best ones in the viewer's language, or in that of the sound. The film's own that name none are most likely theirs, too.
    pub fn readable_subtitles(&self) -> Option<PlayerTrack> {
        let heard = self.heard();
        self.subtitles.with(|all| {
            let best = self.wishes.now().help_among(&labels(all), &heard).map(|place| &all[place]);
            best.or_else(|| all.iter().find(|track| track.label.language.is_empty() && track.label.has_dialogue() && !track.label.is_added)).cloned()
        })
    }

    /// Subtitles for someone who missed a line or has the sound off. They don't count as a choice.
    /// - Returns: false if there are some already, or none that they can read.
    pub fn lend_subtitles(&self) -> bool {
        if self.is_ready_now() { self.lends_again.set(false) }
        if self.lent_over.get().is_some() { return true }
        if !self.is_ready_now() { return false }
        let all = self.subtitles.peek();
        let shown = all.iter().find(|track| track.selected);
        if shown.is_some_and(|shown| shown.label.has_dialogue()) { return false }
        let Some(place) = self.wishes.now().help_among(&labels(&all), &self.heard_language()) else { return false };
        self.lent_over.set(Some(shown.map_or(0, |shown| shown.id)));
        self.with_backend(|backend| backend.select_subtitles(all[place].id));
        true
    }

    /// Goes back to what was there before.
    pub fn take_subtitles_back(&self) {
        self.lends_again.set(false);
        if let Some(before) = self.lent_over.take() { self.with_backend(|backend| backend.select_subtitles(before)) }
    }

    /// The same for every film, or for all anime.
    pub fn set_subtitle_look(&self, look: SubtitleLook) {
        SubtitleSettings::keep(&look, self.is_anime());
        self.with_backend(|backend| backend.set_subtitle_look(&look));
        self.choices.update(|choices| choices.subtitle_look = look);
    }

    /// The controls came or went, and lines that nobody can read help nobody.
    pub fn set_covered(&self, part: i64) {
        if self.choices.peek_with(|choices| choices.covered == part) { return }
        self.choices.update(|choices| choices.covered = part);
        self.with_backend(|backend| backend.set_covered(part));
    }

    /// Below the others, as a second language. 0 for none.
    pub fn select_second_subtitles(&self, id: i64) {
        self.choices.update(|choices| choices.second_subtitles = Some(id));
        self.has_replaced_second.set(false);
        self.wishes.keep_second(self.subtitles.peek_with(|all| label_of(id, all)));
        self.with_backend(|backend| backend.select_second_subtitles(id));
    }

    /// The film's own lines come and go, so one of ours takes their place meanwhile.
    pub fn move_subtitles(&self, on: bool) {
        if on == self.moves_subtitles.peek() { return }
        self.moves_subtitles.set(on);
        self.with_backend(|backend| backend.hide_subtitles(on || self.covers_subtitles.get()));
    }

    /// Something that the film shows through lies over them, and nobody could read either.
    pub fn cover_subtitles(&self, on: bool) {
        if on == self.covers_subtitles.replace(on) { return }
        self.with_backend(|backend| backend.hide_subtitles(on || self.moves_subtitles.peek()));
    }

    pub fn set_subtitle_delay(&self, value: f64) {
        self.stop_fitting_subtitles();
        self.move_subtitles_to(SubtitleTiming { delay: value, rate: self.choices.peek_with(|choices| choices.subtitle_rate) });
        self.has_recalled_delay.set(true);
        self.recalled_delay.replace(None);
        self.has_delay_to_keep.set(true);
        let me = self.me.clone();
        self.keeping_delay.start(async move {
            exec::millis(800).await;
            if let Some(model) = me.upgrade() { model.keep_delay() }
        });
    }

    pub(super) fn keep_delay(&self) {
        if !self.has_delay_to_keep.take() { return }
        self.keeping_delay.cancel();
        // A file for another frame rate is like no other.
        let (delay, rate) = self.choices.peek_with(|choices| (choices.subtitle_delay, choices.subtitle_rate));
        if rate != 1.0 { return }
        if let Some(label) = self.shown_label() { self.wishes.keep_delay(delay, label) }
    }

    fn shown_label(&self) -> Option<TrackLabel> { self.subtitles.peek_with(|all| all.iter().find(|track| track.selected).map(|track| track.label.clone())) }
    fn timing_now(&self) -> SubtitleTiming { self.choices.peek_with(PlayerChoices::subtitle_timing) }

    /// The viewer moved the same subtitles in the episode before.
    fn recall_delay(&self) {
        let Some(shown) = self.shown_label() else { return };
        let fits = self.recalled_delay.borrow().as_ref().map(|recalled| recalled.fits(&shown));
        if fits == Some(false) {
            self.recalled_delay.replace(None);
            return self.move_subtitles_to(SubtitleTiming::default());
        }
        if self.has_recalled_delay.get() || self.timing_now() != SubtitleTiming::default() { return }
        let Some(kept) = self.wishes.now().kept.delay.filter(|kept| kept.fits(&shown)) else { return };
        let delay = kept.seconds;
        self.has_recalled_delay.set(true);
        self.recalled_delay.replace(Some(kept));
        self.move_subtitles_to(SubtitleTiming { delay, ..SubtitleTiming::default() });
    }

    /// The file whose timing can be found out.
    fn file_to_fit(&self) -> Option<PlayerSubtitle> {
        if !self.is_ready_now() { return None }
        let id = self.subtitles.peek_with(|all| {
            all.iter().find(|track| track.selected).filter(|shown| shown.label.is_added && shown.kind != SubtitleKind::Pictures).map(|shown| shown.id)
        })?;
        self.file_of(id)
    }

    fn files(&self) -> Vec<PlayerSubtitle> {
        let mut files = self.item.peek_with(|item| item.subtitles.clone());
        self.choices.peek_with(|choices| files.extend_from_slice(&choices.added_subtitles));
        files
    }

    /// Of what add-ons found, one for each language that isn't in the film and isn't shown already, for a second language below the first.
    pub fn second_from_addons(&self) -> Vec<PlayerTrack> {
        let (all, missing) = (self.subtitles.get(), self.missing.borrow().clone());
        let own: FxHashSet<&str> = all.iter().filter(|track| track.label.addon.is_none() && track.label.has_dialogue() || track.selected)
            .map(|track| track.label.language.as_str()).collect();
        let mut there: BTreeMap<&str, Vec<&PlayerTrack>> = BTreeMap::new();
        for track in all.iter().filter(|track| track.label.addon.is_some() && !track.selected) {
            let is_new = !own.contains(track.label.language.as_str()) && !missing.contains(&track.id);
            if track.is_second || is_new { there.entry(&track.label.language).or_default().push(track) }
        }
        there.values().map(|group| match group.iter().find(|track| track.is_second) {
            Some(second) => (*second).clone(),
            None => self.closest(group.iter().find(|track| track.label.kind == TrackKind::Dialogue).unwrap_or(&group[0]), &all).clone(),
        }).collect()
    }

    /// Where a track that isn't in the film came from. `None` for the film's own.
    pub fn file_of(&self, id: i64) -> Option<PlayerSubtitle> {
        let files = self.files();
        let place = id - (self.subtitles.peek_with(Vec::len) as i64 - files.len() as i64) - 1;
        files.into_iter().nth(usize::try_from(place).ok()?)
    }

    /// Whether there is something to compare the shown file with: the film's own subtitles, or its sound.
    pub fn can_fit_subtitles(&self) -> bool {
        self.phase.note();
        self.subtitles.note();
        self.file_to_fit().is_some() && (self.asks_backend(|backend| backend.can_hear()) || self.own_to_fit().is_some())
    }

    /// The film's own subtitles to compare a file with. In the file's language the lines are the most alike.
    fn own_to_fit(&self) -> Option<i64> {
        let (backend, heard, shown) = (self.backend()?, self.heard_language(), self.shown_label()?);
        self.subtitles.peek_with(|all| {
            let mut best: Option<(i32, i64)> = None;
            for track in all.iter().filter(|track| !track.label.is_added && track.label.has_dialogue() && backend.can_learn_lines(track.id)) {
                let alike = if track.label.language == shown.language { 4 } else if track.label.language == heard { 2 } else { 0 };
                let fits = alike + i32::from(track.kind != SubtitleKind::Pictures);
                if best.is_none_or(|(most, _)| fits > most) { best = Some((fits, track.id)) }
            }
            best.map(|(_, id)| id)
        })
    }

    /// Call it when the player has told of its tracks. Other subtitles start where their file says.
    pub(super) fn fits_subtitles(&self) {
        if !self.is_ready_now() { return }
        self.recall_delay();
        let (before, file) = (self.fitter.moved(), self.file_to_fit());
        if !self.fitter.shows(file.as_ref().map(|file| &file.url)) { return }
        self.stop_learning();
        if before.is_some() { self.move_subtitles_to(SubtitleTiming::default()) }
        // Never against what the viewer set.
        if file.is_none() || !SubtitleSettings::fit_themselves() || self.timing_now() != SubtitleTiming::default() { return }
        self.fit_subtitles(false);
    }

    /// Finds out while the film plays, and moves the file.
    pub fn fit_subtitles(&self, asked: bool) {
        let (Some(file), Some(backend)) = (self.file_to_fit(), self.backend()) else { return };
        // Unasked only where it costs nothing.
        let (knows_ahead, can_hear) = (backend.knows_lines_ahead(), backend.can_hear());
        let own = if asked || knows_ahead { self.own_to_fit() } else { None };
        if own.is_none() && !can_hear { return }
        let mut plan = FitPlan::default();
        if asked { (plan.patience, plan.stays) = (Some(300.0), knows_ahead || SubtitleSettings::fit_themselves() && can_hear) }
        if own.is_some() && !knows_ahead { plan.pause = 0.25 }
        self.fitter.look(file.url, plan, Fitting { model: self.me.clone(), age: self.backend_age.get(), own: Cell::new(own), asked });
    }

    fn use_fit(&self, answer: Option<FitAnswer>, asked: bool) {
        let Some(answer) = answer else {
            if !asked { return }
            return self.say(match self.fitter.state.peek() {
                FitState::Unreadable => tr!("The subtitle file can’t be read for this."),
                _ => tr!("Too little was alike, so the subtitles stay where they are."),
            });
        };
        let (before, time) = (self.timing_now(), self.time.peek());
        let step = answer.timing.place(before.moment(time)) - time;
        if before.distance(answer.timing, time) <= answer.tolerance() { return self.say(tr!("The subtitles fit the film already.")) }
        self.move_subtitles_to(answer.timing);
        // One that follows the film from there on needn't be mentioned each time.
        if !asked && step.abs() < 1.0 && before != SubtitleTiming::default() { return }
        let (me, seconds) = (self.me.clone(), dates::decimals(step.abs(), 1, 1));
        let words = if step < 0.0 { tr!("Subtitles moved %@ s earlier to fit the film.", seconds) } else { tr!("Subtitles moved %@ s later to fit the film.", seconds) };
        self.say_with(words, tr!("Undo"), Some(Rc::new(move || if let Some(model) = me.upgrade() { model.put_subtitles_back() })));
    }

    /// As their file has them, and they stay there.
    pub fn put_subtitles_back(&self) {
        self.choices.update(|choices| choices.subtitle_rate = 1.0);
        self.set_subtitle_delay(0.0);
    }

    pub fn stop_fitting_subtitles(&self) {
        self.fitter.leave_alone();
        self.stop_learning();
    }

    fn stop_learning(&self) {
        self.with_backend(|backend| {
            backend.stop_learning_lines();
            backend.stop_learning_sound();
        });
    }

    fn move_subtitles_to(&self, timing: SubtitleTiming) {
        let timing = SubtitleTiming { delay: (timing.delay * 10.0).round() / 10.0, rate: timing.rate };
        self.choices.update(|choices| choices.set_subtitle_timing(timing));
        self.with_backend(|backend| backend.set_subtitle_timing(timing));
    }

    /// A file of the viewer's may be gone before the film ends, such as one on a stick, so the player gets a copy.
    pub fn add_subtitles_from(&self, file: &Path) -> std::io::Result<()> {
        thread_local! { static LAST: Cell<u64> = const { Cell::new(0) }; }
        LAST.set(LAST.get() + 1);
        let folder = places::temporary().join("Added subtitles").join(format!("{}-{}", std::process::id(), LAST.get()));
        std::fs::create_dir_all(&folder)?;
        let copy = folder.join(file.file_name().ok_or(std::io::ErrorKind::InvalidInput)?);
        std::fs::copy(file, &copy)?;
        let url = Url::from_file_path(&copy).map_err(|()| std::io::ErrorKind::InvalidInput)?;
        let title = copy.file_stem().map(|name| name.to_string_lossy().into_owned()).unwrap_or_default();
        self.add(PlayerSubtitle { url, title, language: String::new(), addon: None });
        Ok(())
    }

    /// - Returns: false for something that is no link.
    pub fn add_subtitles_at(&self, link: &str) -> bool {
        let Some(url) = crate::core::address(link.trim()).filter(|url| matches!(url.scheme(), "http" | "https") && url.host_str().is_some()) else { return false };
        let name = url.path_segments().and_then(|mut parts| parts.next_back()).map(crate::player::LinkParser::decoded).unwrap_or_default();
        let title = name.rsplit_once('.').map_or(name.as_str(), |(stem, _)| stem).to_owned();
        let title = if title.is_empty() { url.host_str().unwrap_or_default().to_owned() } else { title };
        self.add(PlayerSubtitle { url, title, language: String::new(), addon: None });
        true
    }

    /// Shows these, which the viewer picked. An add-on may have found the same file.
    pub fn add(&self, added: PlayerSubtitle) {
        let count = self.subtitles.peek_with(Vec::len);
        if let Some(there) = self.number_of_file(&added.url) { return self.select_subtitles(there) }
        if let Some(hear) = self.on_add.get() { hear(added.clone()) }
        // The film's own come before it, and until the player tells of those nobody knows how many there are.
        let (number, is_early) = (count as i64 + 1, count == 0 && !self.is_ready_now());
        if is_early { self.wants_added.replace(Some(added.url.clone())); }
        if !is_early || !self.files().iter().any(|file| file.url == added.url) {
            let added = [added];
            self.choices.update(|choices| choices.added_subtitles.extend_from_slice(&added));
            self.with_backend(|backend| backend.add_subtitles(&added));
        }
        if !is_early { self.select_subtitles(number) }
    }

    /// The number of the track that is this file, if the player has told of it.
    fn number_of_file(&self, url: &Url) -> Option<i64> {
        let files = self.files();
        let first = self.subtitles.peek_with(Vec::len) as i64 - files.len() as i64;
        let ids: Vec<i64> = files.iter().zip(first + 1..).filter(|(file, _)| file.url == *url).map(|(_, id)| id).collect();
        self.subtitles.peek_with(|all| all.iter().map(|track| track.id).find(|id| ids.contains(id)))
    }

    /// What the viewer added before the film had told of its tracks.
    pub(super) fn show_what_was_wanted(&self) {
        let Some(url) = self.wants_added.borrow().clone() else { return };
        let id = self.number_of_file(&url).filter(|id| self.subtitles.peek_with(|all| all.iter().any(|track| track.id == *id && track.label.is_added)));
        if let Some(id) = id { self.select_subtitles(id) }
    }
}

fn language_of(audio: &[PlayerTrack]) -> String { audio.iter().find(|track| track.selected).map(|track| track.label.language.clone()).unwrap_or_default() }

/// A file that is being compared with the film.
struct Fitting {
    model: Weak<PlayerModel>,
    /// Another player may count the film's own subtitles otherwise, or not know them ahead.
    age: u64,
    own: Cell<Option<i64>>,
    asked: bool,
}

impl FitsSubtitles for Fitting {
    /// Everything that the player can tell about the film by now.
    async fn learn(&self) -> FitClues {
        let Some((backend, now, age)) = self.model.upgrade().and_then(|model| Some((model.backend()?, model.time.peek(), model.backend_age.get()))) else {
            return FitClues::default();
        };
        let lines = match self.own.get().filter(|_| age == self.age) {
            Some(own) => {
                let (told, mut lines) = exec::channel();
                backend.learn_lines(own, Box::new(move |lines| told.send(lines)));
                lines.next().await.unwrap_or_default()
            }
            None => Vec::new(),
        };
        if !backend.can_hear() { return FitClues { lines, now, ..FitClues::default() } }
        let (told, mut heard) = exec::channel::<Arc<Heard>>();
        backend.learn_sound(Box::new(move |heard| told.send(heard)));
        FitClues { lines, heard: heard.next().await.unwrap_or_default(), now }
    }

    fn current(&self) -> SubtitleTiming { self.model.upgrade().map_or_else(SubtitleTiming::default, |model| model.timing_now()) }

    fn placed(&self, places: SubtitlePlaces) { if let Some(model) = self.model.upgrade() { model.with_backend(|backend| backend.set_subtitle_places(places)) } }

    fn done(&self, answer: Option<FitAnswer>) {
        let Some(model) = self.model.upgrade() else { return };
        // Nobody follows them any more, where that costs something.
        if let Some(backend) = model.backend().filter(|backend| !backend.knows_lines_ahead()) {
            self.own.set(None);
            backend.stop_learning_lines();
        }
        model.use_fit(answer, self.asked);
    }
}
