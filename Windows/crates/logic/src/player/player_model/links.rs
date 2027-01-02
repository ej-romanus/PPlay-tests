//! Links that stay silent, that run out or that stall, and a network that lets nothing through.

use super::*;
use crate::player::{Advice, Reach};

/// What is done next, if the film is still there.
type Next = Box<dyn FnOnce(&PlayerModel)>;

impl PlayerModel {
    // Silent links

    /// Nobody has to watch a ring for half a minute while there are other sources. One that has said anything keeps its time.
    pub(super) fn give_way_later(&self) {
        self.giving.cancel();
        if self.is_preparing.get() { return }
        let (me, patience) = (self.me.clone(), self.patience);
        self.giving.start(async move {
            exec::sleep(patience).await;
            let Some(model) = me.upgrade() else { return };
            if !model.asks_backend(|backend| backend.has_answered()) && model.may_give_way() { model.give_way() }
        });
    }

    fn may_give_way(&self) -> bool {
        self.is_opening() && !self.renewing.is_busy() && !self.is_finding.get() && !self.away.get() && !self.is_offline.peek()
            && self.gives_way.get().is_some_and(|gives| gives())
    }

    fn give_way(&self) {
        if !self.can_ask() { return self.give_way_now() }
        self.ask_internet(Some(Box::new(|model| if model.may_give_way() { model.give_way_now() })), Box::new(PlayerModel::wait_for_internet));
    }

    fn give_way_now(&self) {
        PlayerLog::note("Nothing came from the link, so another source gets its turn");
        self.silence.cancel();
        self.set_phase(Phase::Failed(PlaybackFailure::silent()));
        self.report(PlayerReport::Failed);
    }

    /// A link that takes long is asked once more, because some hang or take long the first time and answer at once the second time. After that the viewer
    /// hears about it, unless the link is known to answer: a slow one with its index at the end takes a while, and the player itself notices when it stops.
    pub(super) fn listen(&self) {
        self.silence.cancel();
        if !self.is_opening() || self.is_preparing.get() || self.is_torrent() || self.film.borrow().url.scheme() == "file" { return }
        let answers = self.asks_backend(|backend| backend.has_answered());
        if self.asked_again.get() && answers { return }
        let (me, wait) = (self.me.clone(), self.patience * if answers { 3 } else { 2 });
        self.silence.start(async move {
            exec::sleep(wait).await;
            let Some(model) = me.upgrade() else { return };
            if model.away.get() || !model.is_opening() { return }
            let Some(backend) = model.backend() else { return };
            if backend.knows_tracks() { return }
            let answers = backend.has_answered();
            if !model.asked_again.get() {
                // What is on its way would only be thrown away.
                if answers && backend.asks_again() { return }
                return model.ask_again();
            }
            // If it does come after all, it still plays.
            if !answers { model.renew_or_fail(PlaybackFailure::silent(), false) }
        });
    }

    pub(super) fn ask_again(&self) {
        self.asked_again.set(true);
        self.launch();
        self.listen();
    }

    // Links that run out

    /// So long after a new link, the next one gets a chance of its own.
    const RENEWAL_LASTS: Duration = Duration::from_secs(180);
    /// A server that goes quiet can do so again soon, and a new link costs nothing while the film stays open.
    const RELINK_LASTS: Duration = Duration::from_secs(45);

    fn has_new_links(&self) -> bool { self.on_renew.is_set() && self.item.peek_with(|item| item.magnet.is_none() && item.url.scheme() != "file") }

    /// The same file at an address of now. Not again soon after the last, because then the link isn't what is wrong.
    async fn fresh_item(me: &Weak<PlayerModel>) -> Option<PlayerItem> {
        let asking = {
            let model = me.upgrade()?;
            let is_soon = since(model.renewed.get()).is_some_and(|age| age <= PlayerModel::RENEWAL_LASTS);
            if !model.has_new_links() || model.is_preparing.get() || is_soon { return None }
            model.renewed.set(Some(clock::now()));
            model.on_renew.get()?()
        };
        asking.await.filter(|fresh| fresh.magnet.is_none())
    }

    /// The film's server has gone quiet while the film still plays, or stands still. Where the add-on knows the file at a new address, it goes on from there
    /// without being opened again.
    pub(super) fn relink(&self) {
        let is_soon = [self.renewed.get(), self.relinked.get()].into_iter().any(|last| since(last).is_some_and(|age| age <= PlayerModel::RELINK_LASTS));
        let Some(ask) = self.on_renew.get().filter(|_| !self.relinking.is_busy() && !self.is_preparing.get() && self.has_new_links() && !is_soon) else { return };
        let (me, old) = (self.me.clone(), self.item.peek_with(|item| item.url.clone()));
        self.relinking.start(async move {
            let fresh = ask().await;
            let Some(model) = me.upgrade() else { return };
            // Without an answer the add-on is as far away as the server, as when the network is gone. Then it may be asked again soon.
            let Some(fresh) = fresh.filter(|fresh| fresh.magnet.is_none() && fresh.url.scheme() != "file") else { return };
            let Some(backend) = model.backend().filter(|_| model.item.peek_with(|item| item.url == old)) else { return };
            model.relinked.set(Some(clock::now()));
            model.leads_to(&fresh);
            backend.renew(&fresh);
        });
    }

    /// The headers belong to the server that the link leads to.
    fn leads_to(&self, fresh: &PlayerItem) {
        self.item.update(|item| (item.url, item.headers) = (fresh.url.clone(), fresh.headers.clone()));
        let mut film = self.film.borrow_mut();
        (film.url, film.headers) = (fresh.url.clone(), fresh.headers.clone());
    }

    fn reopen(&self, fresh: &PlayerItem) {
        self.leads_to(fresh);
        self.open();
    }

    pub(super) fn renew_or_open(&self) { self.renew_or(Box::new(PlayerModel::open)) }

    fn renew_or(&self, give_up: Next) {
        // A second one would throw away the link that the first one brings.
        if self.renewing.is_busy() { return }
        if !self.has_new_links() { return give_up(self) }
        self.silence.cancel();
        self.stop_reaching();
        self.set_phase(Phase::Opening);
        self.renew_then(give_up);
    }

    fn renew_then(&self, give_up: Next) {
        let me = self.me.clone();
        self.renewing.start(async move {
            let fresh = PlayerModel::fresh_item(&me).await;
            let Some(model) = me.upgrade() else { return };
            // Nothing more is waited for, and what the player says counts again.
            model.renewing.cancel();
            match fresh { Some(fresh) => model.reopen(&fresh), None => give_up(&model) }
        });
    }

    // Without a connection

    /// It comes from the internet, and not from this computer or the network at home.
    fn needs_internet(&self) -> bool { !self.is_torrent() && Reach::is_needed(&self.film.borrow().url) }

    /// Nothing can come in, and that isn't the source's fault: the computer has no network, or nothing gets through. What is here already plays on.
    pub fn waits_for_internet(&self) -> bool { self.nothing_comes.get() || self.is_offline.get() && self.needs_internet() }

    /// The same without taking note of who asks.
    pub(super) fn lacks_internet(&self) -> bool { self.nothing_comes.peek() || self.is_offline.peek() && self.needs_internet() }

    pub fn is_offline(&self) -> bool { self.is_offline.get() }

    pub fn set_offline(&self, is_offline: bool) {
        if self.is_offline.peek() == is_offline { return }
        self.is_offline.set(is_offline);
        self.connection_changed();
    }

    /// A film that is paused stays paused.
    fn connection_changed(&self) {
        self.back_online.cancel();
        if self.is_offline.peek() || !self.needs_internet() || !self.is_started() { return }
        let me = self.me.clone();
        self.back_online.start(async move {
            // The system says so a little before anything can be reached.
            exec::seconds(1.0).await;
            let Some(model) = me.upgrade().filter(|model| !model.is_offline.peek()) else { return };
            if model.is(&Phase::Failed(PlaybackFailure::offline())) {
                let is_unseen = model.away.get() && !model.in_small_window() && !model.on_television.peek();
                if is_unseen { model.renews_on_return.set(true) } else { model.renew_or_open() }
            } else if model.is_ready_now() && model.buffering.peek() && !model.paused.peek() && !model.asks_backend(|backend| backend.asks_again())
                && !model.away.get() && !model.on_television.peek() {
                // To open it again would leave the television, or throw away what is on its way.
                model.open();
            }
        });
    }

    fn fail(&self, reason: String, unknown_server: bool) {
        self.stop_reaching();
        self.server_is_unknown.set(unknown_server);
        self.set_phase(Phase::Failed(reason));
        self.ask_torrent();
        self.report(PlayerReport::Failed);
        self.tell_system();
    }

    /// A link that has played before gets another chance.
    pub(super) fn renew_or_fail(&self, reason: String, unknown_server: bool) {
        let reason = if self.lacks_internet() && !unknown_server { PlaybackFailure::offline() } else { reason };
        if self.lacks_internet() && !self.nothing_comes.peek() { return self.fail(reason, unknown_server) }
        let fail: Next = { let reason = reason.clone(); Box::new(move |model: &PlayerModel| model.fail(reason, unknown_server)) };
        if !self.has_played.get() || unknown_server {
            // Nobody waits for one that is opened ahead, and it is asked again once somebody does.
            if unknown_server || !self.can_ask() || self.is_preparing.get() { return fail(self) }
            // Whoever hears of a failure takes the next source, and that would fail as well.
            self.silence.cancel();
            return self.ask_internet(Some(fail), Box::new(PlayerModel::wait_for_internet));
        }
        // Nothing starts out of sight.
        if self.away.get() && !self.in_small_window() && !self.on_television.peek() {
            fail(self);
            return self.renews_on_return.set(true);
        }
        self.renew_or(Box::new(move |model| {
            if !model.can_ask() { return fail(model) }
            model.ask_internet(Some(fail), Box::new(PlayerModel::wait_for_internet));
        }));
    }

    // With a network that lets nothing through

    fn can_ask(&self) -> bool { self.reaches.is_set() && self.needs_internet() }

    pub(super) fn stop_reaching(&self) {
        self.reaching.cancel();
        self.nothing_comes.set(false);
    }

    /// The link of a film that opens is silent, which may not be its own fault.
    pub(super) fn ask_about_silence(&self) { self.ask_internet(None, Box::new(PlayerModel::wait_for_internet)) }

    /// - `otherwise`: something does come in, so it is the source.
    /// - `is_gone`: nothing comes in.
    fn ask_internet(&self, otherwise: Option<Next>, is_gone: Next) {
        let Some(reaches) = self.reaches.get().filter(|_| self.can_ask() && !self.is_preparing.get() && !self.nothing_comes.peek()) else { return };
        // The computer knows it already.
        if self.is_offline.peek() {
            if otherwise.is_some() { is_gone(self) }
            return;
        }
        // Whoever has something to do in both cases comes first. A silent link alone asks every few seconds, and it may just be slow.
        let is_soon = since(self.reached.get()).is_some_and(|age| age <= Duration::from_secs(10));
        if otherwise.is_none() && (self.reaching.is_busy() || is_soon) { return }
        let me = self.me.clone();
        self.reaching.start(async move {
            let answers = reaches().await;
            let Some(model) = me.upgrade() else { return };
            model.reaching.cancel();
            if answers { model.reached.set(Some(clock::now())) }
            if !answers { is_gone(&model) } else if let Some(otherwise) = otherwise { otherwise(&model) }
        });
    }

    /// The film can't open or go on. Says why, and opens it where it was once something comes in again.
    pub(super) fn wait_for_internet(&self) {
        let Some(reaches) = self.reaches.get() else { return };
        PlayerLog::note("Nothing comes in from the internet, so the film waits");
        self.silence.cancel();
        self.nothing_comes.set(true);
        self.set_phase(Phase::Failed(PlaybackFailure::no_internet()));
        self.report(PlayerReport::Failed);
        self.tell_system();
        let (me, pause, began) = (self.me.clone(), self.patience / 4, clock::now());
        self.reaching.start(async move {
            loop {
                exec::sleep(pause).await;
                // Nothing starts out of sight.
                if me.upgrade().is_none_or(|model| model.away.get()) || !reaches().await { continue }
                let Some(model) = me.upgrade() else { return };
                if model.away.get() { continue }
                PlayerLog::note(&format!("Something comes in again after {} s", clock::now().saturating_duration_since(began).as_secs()));
                model.stop_reaching();
                return model.renew_or_open();
            }
        });
    }

    /// The player has shown this film before, so it isn't the film. It opens again where it is, with a new link if there is one.
    pub(super) fn come_back(&self) {
        if !self.can_ask() || self.away.get() { return self.come_back_now() }
        self.set_phase(Phase::Opening);
        self.ask_internet(Some(Box::new(PlayerModel::come_back_now)), Box::new(PlayerModel::wait_for_internet));
    }

    fn come_back_now(&self) {
        if !self.has_shown.get() { return self.renew_or_fail(PlaybackFailure::silent(), false) }
        // Nothing starts out of sight, and the link says nothing about the film. So it waits. On a television or in the small window somebody still watches.
        let is_watched = self.in_small_window() || self.on_television.peek() || self.plays() && self.may_be_on_television();
        if self.away.get() && !(self.comebacks.get() < 2 && is_watched) {
            self.set_phase(Phase::Opening);
            self.comes_back_on_return.set(true);
            // It stands still until then, and the app may be ended meanwhile. The account hears of the place when a film pauses.
            self.save();
            self.paused.set(true);
            self.report(PlayerReport::Paused(true));
            return self.tell_system();
        }
        if self.comebacks.get() >= 2 { return self.renew_or_fail(PlaybackFailure::silent(), false) }
        self.comebacks.set(self.comebacks.get() + 1);
        self.silence.cancel();
        self.set_phase(Phase::Opening);
        self.renewing.cancel();
        self.renew_then(Box::new(PlayerModel::open));
    }

    /// The first time at a place the film opens again there, because the connection may be back.
    pub(super) fn cut_off(&self) {
        if self.paused_by_itself.get() { self.sets_playing(true) }
        if self.lacks_internet() { return self.renew_or_fail(PlaybackFailure::offline(), false) }
        let time = self.time.peek();
        if (time - self.cut_at.get()).abs() < 10.0 { return self.renew_or_fail(PlaybackFailure::cut_off(), false) }
        self.cut_at.set(time);
        self.open();
    }

    /// The torrent engine can know better what went wrong than the player, such as that the device is full.
    fn ask_torrent(&self) {
        let Some(magnet) = self.item.peek_with(|item| item.magnet.clone()) else { return };
        let (me, torrents, failure) = (self.me.clone(), self.torrents.clone(), self.phase.peek());
        spawn(async move {
            let Some(why) = torrents.activity(&magnet).await.and_then(|activity| activity.error) else { return };
            if let Some(model) = me.upgrade().filter(|model| model.is(&failure)) { model.set_phase(Phase::Failed(pplay_base::tr_known(&why))) }
        });
    }

    // Streams that stall

    /// Most skips land at once, and a spinner that only flashes looks like a fault.
    pub(super) fn show_waiting(&self, waits: bool) {
        self.wait_notice.cancel();
        self.stall_watch.cancel();
        if !waits && self.trouble.peek() == Some(Trouble::Stalls) { self.trouble.set(None) }
        if !waits || self.is_opening() { return self.buffering.set(waits) }
        self.watch_stall();
        let buffering = self.buffering.state();
        self.wait_notice.start(async move {
            exec::millis(300).await;
            buffering.set(true);
        });
    }

    /// The player waits for a while before it says that a connection is dead. Most dead ones are alive again when the film is opened once more. Not for a
    /// torrent, where people come and go.
    fn watch_stall(&self) {
        if !self.is_ready_now() || self.paused.peek() || self.is_torrent() || self.film.borrow().url.scheme() == "file" || self.is_preparing.get() { return }
        let (me, is_after_skip) = (self.me.clone(), self.is_landing.peek());
        let (mut last, mut quiet, mut waited) = (self.buffered.peek(), 0.0, 0.0);
        self.stall_watch.start(async move {
            loop {
                exec::seconds(1.0).await;
                let Some(model) = me.upgrade() else { return };
                // Opening the film again would leave the television.
                if model.paused.peek() || model.away.get() || model.on_television.peek() { continue }
                // Opening it again would only throw away the picture.
                if model.lacks_internet() || model.asks_backend(|backend| backend.opens_for_television()) {
                    (quiet, waited) = (0.0, 0.0);
                    continue;
                }
                waited += 1.0;
                // A short wait is over before anyone minds.
                if waited == 2.0 && !is_after_skip && model.stall.borrow_mut().ran_dry(uptime()) == Advice::OtherSource { model.tell(Trouble::Slow) }
                let buffered = model.buffered.peek();
                if (buffered - last).abs() > 0.2 { (last, quiet) = (buffered, 0.0) } else { quiet += 1.0 }
                if model.asks_backend(|backend| backend.asks_again()) {
                    if quiet == Stall::PATIENCE && !is_after_skip { model.say(tr!("The stream stopped. Connecting again.")) }
                    // It may go on any moment. Until then the viewer can take another source.
                    if waited == Stall::AFTER_SKIP { model.tell_it_stalls() }
                    continue;
                }
                let advice = model.stall.borrow_mut().waits(quiet, is_after_skip, uptime());
                match advice {
                    Advice::Wait => {}
                    Advice::Reconnect => {
                        model.say(tr!("The stream stopped. Connecting again."));
                        model.buffering.set(false);
                        return model.open();
                    }
                    Advice::OtherSource => {
                        drop(model);
                        // The connection was new already, so it may be the link.
                        let fresh = PlayerModel::fresh_item(&me).await;
                        let Some(model) = me.upgrade() else { return };
                        return match fresh { Some(fresh) => model.reopen(&fresh), None => model.tell_it_stalls() };
                    }
                }
            }
        });
    }

    /// The film stands still. Another source only helps if anything comes in at all.
    fn tell_it_stalls(&self) {
        if !self.can_ask() { return self.tell(Trouble::Stalls) }
        self.ask_internet(Some(Box::new(|model| if model.buffering.peek() { model.tell(Trouble::Stalls) })), Box::new(|model| {
            if !model.buffering.peek() { return }
            PlayerLog::note("Nothing comes in from the internet, so the film stands still");
            model.say(PlaybackFailure::no_internet());
            // The next look is after the same time again.
            model.stall_watch.cancel();
            model.watch_stall();
        }));
    }

    fn tell(&self, trouble: Trouble) {
        self.trouble.set(Some(trouble));
        self.trouble_end.cancel();
        // A film that stands still keeps the way out on the screen. It goes when there is a picture again.
        if trouble != Trouble::Slow { return }
        let signal = self.trouble.state();
        self.trouble_end.start(async move {
            exec::seconds(20.0).await;
            signal.set(None);
        });
    }
}
