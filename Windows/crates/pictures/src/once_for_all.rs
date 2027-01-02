//! Work that several want at the same time.

use std::collections::hash_map::Entry;
use std::future::Future;
use std::hash::Hash;
use std::pin::Pin;
use std::sync::{Arc, Mutex};
use std::task::{Context, Poll, Wake, Waker};

use rustc_hash::FxHashMap;

type Work<V> = Pin<Box<dyn Future<Output = Option<V>> + Send>>;

enum State<V> { Goes(Work<V>), Over(Option<V>) }

struct Job<V, N> {
    state: Mutex<State<V>>,
    asking: Arc<Asking>,
    /// How many wait. Only looked at with the list of jobs in hand.
    waiting: Mutex<usize>,
    note: N,
}

/// Everyone who wants to know when it goes on.
#[derive(Default)]
struct Asking(Mutex<Vec<Option<Waker>>>);

impl Asking {
    fn note(&self, place: &mut Option<usize>, waker: &Waker) {
        let mut all = self.0.lock().unwrap();
        match *place {
            Some(at) => match &mut all[at] { Some(known) if known.will_wake(waker) => {} other => *other = Some(waker.clone()) },
            None => { all.push(Some(waker.clone())); *place = Some(all.len() - 1) }
        }
    }
    fn tell(&self) {
        // Called outside, because whoever wakes up can ask at once.
        let all: Vec<Waker> = self.0.lock().unwrap().iter_mut().filter_map(Option::take).collect();
        for waker in all { waker.wake() }
    }
}

impl Wake for Asking {
    fn wake(self: Arc<Self>) { self.tell() }
    fn wake_by_ref(self: &Arc<Self>) { self.tell() }
}

type Jobs<K, V, N> = Mutex<FxHashMap<K, Arc<Job<V, N>>>>;

/// Does a piece of work once for everyone who wants it at the same time, and stops it when nobody does any more.
///
/// It has no thread of its own: whoever waits moves the work on. `N` is a note that everyone who joins gets to see.
pub struct OnceForAll<K, V, N = ()> { jobs: Arc<Jobs<K, V, N>> }

impl<K, V, N> Default for OnceForAll<K, V, N> { fn default() -> Self { OnceForAll { jobs: Arc::default() } } }

impl<K: Hash + Eq + Clone + Send + 'static, V: Clone + Send + 'static> OnceForAll<K, V> {
    /// `None` if the work gives nothing, or was stopped.
    pub fn value<F: Future<Output = Option<V>> + Send + 'static>(&self, key: K, work: impl FnOnce() -> F) -> Waiting<K, V, ()> {
        self.noted(key, || (work(), ()), |()| {})
    }
}

impl<K: Hash + Eq + Clone + Send + 'static, V: Clone + Send + 'static, N> OnceForAll<K, V, N> {
    /// - `joins`: for one that goes on already.
    pub fn noted<F: Future<Output = Option<V>> + Send + 'static>(&self, key: K, work: impl FnOnce() -> (F, N), joins: impl FnOnce(&N)) -> Waiting<K, V, N> {
        let mut jobs = self.jobs.lock().unwrap();
        let job = match jobs.entry(key.clone()) {
            Entry::Occupied(job) => {
                let job = job.get().clone();
                *job.waiting.lock().unwrap() += 1;
                drop(jobs);
                joins(&job.note);
                job
            }
            Entry::Vacant(place) => {
                let (work, note) = work();
                place.insert(Arc::new(Job { state: Mutex::new(State::Goes(Box::pin(work))), asking: Arc::default(), waiting: Mutex::new(1), note })).clone()
            }
        };
        Waiting { jobs: self.jobs.clone(), key, job, place: None }
    }

    #[cfg(test)]
    pub fn count(&self) -> usize { self.jobs.lock().unwrap().len() }
}

/// One that waits. Letting go of it is how one stops waiting.
pub struct Waiting<K: Hash + Eq, V, N> { jobs: Arc<Jobs<K, V, N>>, key: K, job: Arc<Job<V, N>>, place: Option<usize> }

impl<K: Hash + Eq, V, N> Waiting<K, V, N> {
    /// Another one can have the same name by now.
    fn forget(&self, jobs: &mut FxHashMap<K, Arc<Job<V, N>>>) {
        if jobs.get(&self.key).is_some_and(|job| Arc::ptr_eq(job, &self.job)) { jobs.remove(&self.key); }
    }
}

impl<K: Hash + Eq + Unpin, V: Clone, N> Future for Waiting<K, V, N> {
    type Output = Option<V>;

    fn poll(mut self: Pin<&mut Self>, context: &mut Context) -> Poll<Option<V>> {
        let this = &mut *self;
        // First, so that nothing is missed between looking and waiting.
        this.job.asking.note(&mut this.place, context.waker());
        let (value, before) = {
            let mut state = this.job.state.lock().unwrap();
            match &mut *state {
                State::Over(value) => return Poll::Ready(value.clone()),
                State::Goes(work) => {
                    let waker = Waker::from(this.job.asking.clone());
                    let Poll::Ready(value) = work.as_mut().poll(&mut Context::from_waker(&waker)) else { return Poll::Pending };
                    (value.clone(), std::mem::replace(&mut *state, State::Over(value)))
                }
            }
        };
        drop(before);
        this.forget(&mut this.jobs.lock().unwrap());
        this.job.asking.tell();
        Poll::Ready(value)
    }
}

impl<K: Hash + Eq, V, N> Drop for Waiting<K, V, N> {
    fn drop(&mut self) {
        {
            let mut jobs = self.jobs.lock().unwrap();
            let mut waiting = self.job.waiting.lock().unwrap();
            *waiting -= 1;
            if *waiting > 0 {
                drop((waiting, jobs));
                // The others are told as well when it goes on, so whoever leaves takes nothing along.
                if let Some(place) = self.place { self.job.asking.0.lock().unwrap()[place] = None }
                return
            }
            drop(waiting);
            self.forget(&mut jobs);
        }
        // Stops here, outside of every lock.
        let before = std::mem::replace(&mut *self.job.state.lock().unwrap(), State::Over(None));
        drop(before);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use pplay_base::exec::{all, run_until, sleep, spawn, within};
    use std::sync::atomic::{AtomicUsize, Ordering::SeqCst};
    use std::time::Duration;

    struct Held(Arc<AtomicUsize>);
    impl Drop for Held { fn drop(&mut self) { self.0.fetch_add(1, SeqCst); } }

    #[test]
    fn work_is_done_once_and_stops_with_the_last_one() {
        let (once, started, stopped) = (Arc::new(OnceForAll::<u8, u8>::default()), Arc::new(AtomicUsize::new(0)), Arc::new(AtomicUsize::new(0)));
        let (sender, receiver) = std::sync::mpsc::channel::<Waker>();
        let ask = |once: &OnceForAll<u8, u8>| {
            let (started, stopped, sender) = (started.clone(), stopped.clone(), sender.clone());
            once.value(1, move || {
                started.fetch_add(1, SeqCst);
                let held = Held(stopped);
                let mut is_second = false;
                std::future::poll_fn(move |context| {
                    let _ = &held;
                    if std::mem::replace(&mut is_second, true) { return Poll::Ready(Some(7)) }
                    let _ = sender.send(context.waker().clone());
                    Poll::Pending
                })
            })
        };
        let (one, two, three) = (ask(&once), ask(&once), ask(&once));
        drop(three);
        let task = spawn(async move { one.await; });
        pplay_base::exec::run_due();
        // The one that moved it on leaves, and the other one takes over.
        task.cancel();
        let waker = receiver.recv().unwrap();
        std::thread::spawn(move || waker.wake());
        assert_eq!(run_until(all([two])), [Some(7)]);
        assert_eq!((started.load(SeqCst), stopped.load(SeqCst), once.count()), (1, 1, 0));
        let alone = ask(&once);
        assert_eq!(run_until(async { within(Duration::from_millis(5), sleep(Duration::from_secs(1))).await }), None);
        drop(alone);
        assert_eq!((started.load(SeqCst), stopped.load(SeqCst), once.count()), (2, 2, 0));
    }
}
