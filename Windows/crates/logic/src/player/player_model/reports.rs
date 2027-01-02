//! What the player reports.

use super::*;
use crate::player::{BatteryNow, InfoOfAll, Resume};

impl PlayerModel {
    pub(super) fn hears(&self, event: PlayerEvent) {
        // Also while a torrent sleeps, or this screen would stay the remote of a television that is off.
        if let PlayerEvent::Television(there) = event { self.moved_to_television(there) }
        // The television's own remote wakes a torrent that stopped while the film was paused there.
        if self.asleep.get() && self.on_television.peek() && event == PlayerEvent::Paused(false) { return self.play() }
        // The rest would be about the last film, or about a torrent that was stopped.
        if self.is_finding.get() || self.renewing.is_busy() || self.asleep.get() { return }
        if self.nothing_comes.peek() && matches!(event, PlayerEvent::Failed { .. } | PlayerEvent::LostTouch | PlayerEvent::WantsLink) { return }
        self.takes_in(event);
        if self.away.get() && self.is_idle() { self.sleep() }
    }

    fn takes_in(&self, event: PlayerEvent) {
        match event {
            PlayerEvent::Ready => {
                self.silence.cancel();
                self.stop_reaching();
                self.set_phase(Phase::Ready);
                let time = self.time.peek();
                self.ready_at.set(time);
                if self.moved_since.take() && (time - self.launched_at.get()).abs() > 0.5 { self.seek(time) }
                if self.covers_subtitles.get() || self.moves_subtitles.peek() { self.with_backend(|backend| backend.hide_subtitles(true)) }
                self.fits_subtitles();
                self.tell_system();
            }
            PlayerEvent::Paused(paused) => {
                self.paused_by_itself.set(paused && !self.paused.peek());
                self.paused.set(paused);
                if !paused && self.is(&Phase::Ended) { self.set_phase(Phase::Ready) }      // played again from the small window
                // The small window and the end of a film pause without asking.
                if self.is_ready_now() { self.sets_playing(!paused) }
                if paused { self.save() }
                self.note_battery();
                self.stay_awake();
                self.report(PlayerReport::Paused(paused));
                self.tell_system();
            }
            PlayerEvent::Waiting(waits) => self.show_waiting(waits),
            PlayerEvent::Picture => self.shows_picture(),
            PlayerEvent::Time { at, duration, buffered } => {
                self.moved(at, duration, buffered);
                if self.is_ready_now() { self.report(PlayerReport::Moved { to: self.time.peek(), of: duration }) }
            }
            PlayerEvent::Tracks { audio, subtitles } => {
                let shows_some = subtitles.iter().any(|track| track.selected);
                self.audio.set(audio);
                self.subtitles.set(subtitles);
                self.renumber();
                if self.tells_of_missing.get() && shows_some { self.end_notice() }
                self.show_what_was_wanted();
                if self.lends_again.get() && self.is_ready_now() && self.subtitles.peek_with(|all| !all.is_empty()) { self.lend_subtitles(); }
                self.look_at_new_subtitles();
                self.use_online();
                self.fits_subtitles();
            }
            PlayerEvent::MissedSubtitles { id, second } => self.replace_missing(id, second),
            PlayerEvent::Chapters(chapters) => self.chapters.set(chapters),
            PlayerEvent::Television(_) => {}
            PlayerEvent::Shape(shape) => self.shape.set(shape),
            PlayerEvent::TelevisionWays(ways) => self.television_ways.set(ways),
            PlayerEvent::PictureState(state) => self.picture_state.set(state),
            PlayerEvent::Notice(words) => self.say(words),
            PlayerEvent::StaysHere => self.tell_of_television(TelevisionProblem::OnlySound),
            PlayerEvent::LeavesTelevision(problem) => self.tell_of_television(problem),
            PlayerEvent::DecodesSlowly => if !self.said_slowly.replace(true) {
                self.say(tr!("This device has no hardware for this film’s format, so it uses more battery and can get warm."))
            },
            PlayerEvent::Info(mut rows) => {
                self.activity.peek_with(|activity| if let Some(activity) = activity { rows.extend(activity.rows.iter().cloned()) });
                self.info.set(Some(PlaybackInfo::new(rows, InfoOfAll {
                    opened: timed(&self.opened, |_| {}), skipped: timed(&self.skipped, |_| {}), memory: device().memory(), battery: self.battery_use.borrow().words(),
                    heat: device().heat(),
                })));
            }
            PlayerEvent::Ended => self.ended(),
            PlayerEvent::Failed { reason, unknown_server } => {
                let may_ask = !unknown_server && self.is_opening() && !self.asked_again.get() && !self.is_torrent();
                if may_ask && reason == PlaybackFailure::not_opened() { return self.ask_again() }
                self.silence.cancel();
                self.renew_or_fail(reason, unknown_server);
            }
            PlayerEvent::LostTouch => if self.lacks_internet() { self.renew_or_fail(PlaybackFailure::offline(), false) } else { self.come_back() },
            PlayerEvent::WantsLink => {
                self.relink();
                if self.is_opening() { self.ask_about_silence() }
            }
        }
    }

    fn shows_picture(&self) {
        self.showing.set(true);
        self.has_played.set(true);
        self.has_shown.set(true);
        self.comebacks.set(0);
        self.is_landing.set(false);
        if self.trouble.peek() == Some(Trouble::Stalls) { self.trouble.set(None) }
        if timed(&self.opened, |_| {}).is_none() && let Some(seconds) = timed(&self.opened, |watch| watch.stop(uptime())) {
            PlayerLog::note(&format!("First picture after {seconds:.1} s in all"));
        }
        timed(&self.skipped, |watch| watch.stop(uptime()));
        // The next report is where it really landed, and while paused there is only that one.
        if self.lands_nearby.get() || self.paused.peek() { self.seeking_until.set(None) }
        self.tell_what_is_in_it();
    }

    fn ended(&self) {
        let (time, duration) = (self.time.peek(), self.duration.peek());
        if !Resume::is_end(time, duration) {
            self.save();
            self.cut_off();
            return self.tell_system();
        }
        if self.repeats.peek() && duration > 0.0 && self.may_repeat.get().is_none_or(|may| may()) {
            self.set_phase(Phase::Ended);
            // The player still has to say that it stopped.
            let me = self.me.clone();
            return exec::soon(move || if let Some(model) = me.upgrade() { model.play_again() });
        }
        if duration > 0.0 { self.time.set(duration) }
        // The player may say that it stopped only after this, when it no longer counts.
        self.sets_playing(false);
        self.paused.set(true);
        self.set_phase(Phase::Ended);
        self.save();
        self.report(PlayerReport::Ended);
        self.tell_system();
    }

    fn moved(&self, seconds: f64, duration: f64, buffered: f64) {
        // Reports from before a seek would make the timeline jump back.
        let seeks = self.seeking_until.get().is_some_and(|until| clock::now() < until);
        if !self.moved_since.get() && (!seeks || (seconds - self.time.peek()).abs() < 2.0) { self.time.set(seconds) }
        self.buffered.set(buffered);
        if duration != self.duration.peek() {
            self.duration.set(duration);
            self.tell_system();
        } else if let Some(system) = self.system() { system.follow() }
        if (self.time.peek() - self.last_saved.get()).abs() >= 10.0 {
            self.save();
            self.note_battery();
        }
    }

    /// A player can list the subtitles in another way once it knows more, so what was picked can have another number then. The film opens with that the
    /// next time.
    fn renumber(&self) {
        if !self.is_ready_now() || self.lent_over.get().is_some() || self.wants_added.borrow().is_some() { return }
        let (shown, below) = self.subtitles.peek_with(|all| {
            (all.iter().find(|track| track.selected).map(|track| track.id), all.iter().find(|track| track.is_second).map(|track| track.id))
        });
        let (first, second) = self.choices.peek_with(|choices| (choices.subtitles, choices.second_subtitles));
        let changed = |chosen: Option<i64>, now: Option<i64>| now.filter(|_| chosen.unwrap_or(0) > 0 && now != chosen);
        if let Some(id) = changed(first, shown) { self.choices.update(|choices| choices.subtitles = Some(id)) }
        if let Some(id) = changed(second, below) { self.choices.update(|choices| choices.second_subtitles = Some(id)) }
    }

    pub(super) fn note_battery(&self) {
        let Some(battery) = device().battery() else { return };
        let drawn = self.picture_now().short(false);
        self.battery_use.borrow_mut().note(BatteryNow {
            level: battery.level, is_charging: battery.is_charging, is_playing: !self.paused.peek() && self.is_ready_now(), heat: device().heat(),
            speed: self.choices.peek_with(|choices| choices.speed), drawn: drawn.as_deref(),
        }, uptime());
    }
}
