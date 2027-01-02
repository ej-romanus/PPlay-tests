//! The few threads on which pictures are made.

use std::cmp::Ordering;
use std::collections::BinaryHeap;
use std::future::Future;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::pin::Pin;
use std::sync::atomic::{AtomicBool, AtomicU8, Ordering::SeqCst};
use std::sync::{Arc, Condvar, Mutex};
use std::task::{Context, Poll, Wake, Waker};

/// Which one is next when several wait.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord)]
#[repr(u8)]
pub enum Haste { /** What will only be looked at later. */ Low, #[default] Normal, /** What the page is about. */ VeryHigh }

enum Job { Once(Box<dyn FnOnce() + Send>), Goes(Arc<Work>) }

struct Place { haste: u8, number: u64, job: Job }

impl PartialEq for Place { fn eq(&self, other: &Self) -> bool { self.number == other.number } }
impl Eq for Place {}
impl PartialOrd for Place { fn partial_cmp(&self, other: &Self) -> Option<Ordering> { Some(self.cmp(other)) } }
/// Of those in the same haste, the one that came first.
impl Ord for Place { fn cmp(&self, other: &Self) -> Ordering { self.haste.cmp(&other.haste).then(other.number.cmp(&self.number)) } }

#[derive(Default)]
struct Queue { places: BinaryHeap<Place>, next: u64, threads: usize, resting: usize, /** Of those, how many were told to get up. */ called: usize,
    is_closed: bool }

struct Shop { queue: Mutex<Queue>, bell: Condvar, most: usize, name: &'static str }

/// So many threads, started when they are needed, and a line in front of them in which whoever is in more haste goes first. What is asynchronous runs
/// here too, up to where it waits.
pub struct Crew(Arc<Shop>);

impl Crew {
    pub fn new(name: &'static str, most: usize) -> Crew { Crew(Arc::new(Shop { queue: Mutex::default(), bell: Condvar::new(), most, name })) }

    pub fn add(&self, haste: Haste, job: impl FnOnce() + Send + 'static) { Shop::add(&self.0, haste as u8, Job::Once(Box::new(job))) }

    /// Starts something, and gives what it will have found. Letting go of that stops it.
    pub fn run<T: Send + 'static>(&self, haste: Haste, work: impl Future<Output = Option<T>> + Send + 'static) -> Running<T> {
        let found = Arc::new(Mutex::new(Found { value: None, is_over: false, waker: None }));
        let place = Finds(found.clone());
        let work = Arc::new(Work {
            future: Mutex::new(Some(Box::pin(async move {
                let value = work.await;
                place.0.lock().unwrap().value = value;
                drop(place);
            }))),
            haste: AtomicU8::new(haste as u8), state: AtomicU8::new(WAITS), is_off: AtomicBool::new(false), shop: self.0.clone(),
        });
        Shop::add(&self.0, haste as u8, Job::Goes(work.clone()));
        Running { work, found }
    }
}

impl Drop for Crew {
    fn drop(&mut self) {
        // What waits is done first.
        self.0.queue.lock().unwrap().is_closed = true;
        self.0.bell.notify_all();
    }
}

impl Shop {
    fn add(self: &Arc<Self>, haste: u8, job: Job) {
        let mut queue = self.queue.lock().unwrap();
        let number = queue.next;
        queue.next += 1;
        queue.places.push(Place { haste, number, job });
        if queue.resting > queue.called { queue.called += 1; drop(queue); self.bell.notify_one(); return }
        if queue.threads == self.most { return }
        queue.threads += 1;
        let (name, shop) = (format!("{} {}", self.name, queue.threads), self.clone());
        drop(queue);
        if std::thread::Builder::new().name(name).spawn(move || shop.serve()).is_err() { self.queue.lock().unwrap().threads -= 1 }
    }

    fn serve(self: Arc<Self>) {
        let mut queue = self.queue.lock().unwrap();
        loop {
            if let Some(place) = queue.places.pop() {
                drop(queue);
                match place.job {
                    Job::Once(job) => { if catch_unwind(AssertUnwindSafe(job)).is_err() { log::error!("work on a picture stopped") } }
                    Job::Goes(work) => work.go_on(),
                }
                queue = self.queue.lock().unwrap();
                continue;
            }
            if queue.is_closed { queue.threads -= 1; return }
            queue.resting += 1;
            queue = self.bell.wait(queue).unwrap();
            // Another one may have been faster, or nobody called. Then it lies down again.
            queue.resting -= 1;
            queue.called = queue.called.saturating_sub(1);
        }
    }
}

const RESTS: u8 = 0;
const WAITS: u8 = 1;
const RUNS: u8 = 2;
/// It runs, and is to run again.
const AGAIN: u8 = 3;

struct Work { future: Mutex<Option<Pin<Box<dyn Future<Output = ()> + Send>>>>, haste: AtomicU8, state: AtomicU8, is_off: AtomicBool, shop: Arc<Shop> }

impl Work {
    fn go_on(self: Arc<Self>) {
        // It can stand in the line twice, once for each haste.
        if self.state.compare_exchange(WAITS, RUNS, SeqCst, SeqCst).is_err() { return }
        {
            let mut future = self.future.lock().unwrap();
            let is_over = future.as_mut().is_none_or(|work| {
                let waker = Waker::from(self.clone());
                match catch_unwind(AssertUnwindSafe(|| work.as_mut().poll(&mut Context::from_waker(&waker)).is_ready())) {
                    Ok(is_over) => is_over,
                    Err(_) => { log::error!("a picture could not be made"); true }
                }
            });
            if is_over { *future = None }
        }
        if self.is_off.load(SeqCst) { self.let_go() }
        if self.state.compare_exchange(RUNS, RESTS, SeqCst, SeqCst).is_err() {
            self.state.store(WAITS, SeqCst);
            Shop::add(&self.shop, self.haste.load(SeqCst), Job::Goes(self.clone()));
        }
    }

    fn let_go(&self) {
        // Whoever runs it right now looks again afterwards.
        if let Ok(mut future) = self.future.try_lock() { let before = future.take(); drop(future); drop(before) }
    }

    fn hurry(self: &Arc<Self>, haste: Haste) {
        let haste = haste as u8;
        if self.haste.fetch_max(haste, SeqCst) < haste && self.state.load(SeqCst) == WAITS { Shop::add(&self.shop, haste, Job::Goes(self.clone())) }
    }
}

impl Wake for Work {
    fn wake(self: Arc<Self>) { self.wake_by_ref() }
    fn wake_by_ref(self: &Arc<Self>) {
        loop {
            match self.state.load(SeqCst) {
                RESTS => if self.state.compare_exchange(RESTS, WAITS, SeqCst, SeqCst).is_ok() {
                    return Shop::add(&self.shop, self.haste.load(SeqCst), Job::Goes(self.clone()))
                },
                RUNS => if self.state.compare_exchange(RUNS, AGAIN, SeqCst, SeqCst).is_ok() { return },
                _ => return,
            }
        }
    }
}

struct Found<T> { value: Option<T>, is_over: bool, waker: Option<Waker> }

/// Says that it is over, however the work ended.
struct Finds<T>(Arc<Mutex<Found<T>>>);

impl<T> Drop for Finds<T> {
    fn drop(&mut self) {
        let mut found = self.0.lock().unwrap();
        found.is_over = true;
        let waker = found.waker.take();
        drop(found);
        if let Some(waker) = waker { waker.wake() }
    }
}

pub struct Running<T> { work: Arc<Work>, found: Arc<Mutex<Found<T>>> }

/// Puts work further in front.
#[derive(Clone)]
pub struct Hurry(Arc<Work>);

impl Hurry { pub fn up(&self, haste: Haste) { self.0.hurry(haste) } }

impl<T> Running<T> { pub fn hurry(&self) -> Hurry { Hurry(self.work.clone()) } }

impl<T> Future for Running<T> {
    type Output = Option<T>;
    fn poll(self: Pin<&mut Self>, context: &mut Context) -> Poll<Option<T>> {
        let mut found = self.found.lock().unwrap();
        if found.is_over { return Poll::Ready(found.value.take()) }
        if !found.waker.as_ref().is_some_and(|waker| waker.will_wake(context.waker())) { found.waker = Some(context.waker().clone()) }
        Poll::Pending
    }
}

impl<T> Drop for Running<T> {
    fn drop(&mut self) {
        if self.found.lock().unwrap().is_over { return }
        self.work.is_off.store(true, SeqCst);
        self.work.let_go();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::mpsc;

    #[test]
    fn whoever_is_in_haste_goes_first() {
        let (crew, (gate, opens), (say, said)) = (Crew::new("test", 1), mpsc::channel::<()>(), mpsc::channel());
        crew.add(Haste::Normal, move || opens.recv().unwrap());
        let add = |haste, name: &'static str| { let say = say.clone(); crew.run(haste, async move { say.send(name).unwrap(); Some(()) }) };
        let low = add(Haste::Low, "ahead");
        let _one = add(Haste::Normal, "one");
        let _two = add(Haste::Normal, "two");
        let _urgent = add(Haste::VeryHigh, "urgent");
        drop(add(Haste::VeryHigh, "nobody waits for it"));
        let late = add(Haste::Low, "late");
        low.hurry().up(Haste::VeryHigh);
        gate.send(()).unwrap();
        pplay_base::exec::run_until(late);
        assert_eq!(said.try_iter().collect::<Vec<_>>(), ["urgent", "ahead", "one", "two", "late"]);
    }

    #[test]
    fn a_fault_ends_only_its_own_picture() {
        let crew = Crew::new("test", 2);
        assert_eq!(pplay_base::exec::run_until(crew.run(Haste::Normal, async { if true { panic!("on purpose") } Some(1) })), None);
        assert_eq!(pplay_base::exec::run_until(crew.run(Haste::Normal, async { Some(1) })), Some(1));
    }
}
