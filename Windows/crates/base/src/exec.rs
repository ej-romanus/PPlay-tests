//! Work on the window's thread, between two pictures.
//!
//! [`spawn`] is what `Task { @MainActor in … }` is in Swift, and [`sleep`] is `Task.sleep`. A task that is cancelled is dropped where
//! it waits, so nothing in it has to ask whether it still counts. [`blocking`] takes heavy or waiting work to another thread.

use std::any::Any;
use std::cell::{Cell, RefCell};
use std::cmp::Reverse;
use std::collections::{BinaryHeap, VecDeque};
use std::future::Future;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::pin::Pin;
use std::rc::Rc;
use std::sync::{Arc, Condvar, Mutex, OnceLock, mpsc};
use std::task::{Context, Poll, Wake, Waker};
use std::time::{Duration, Instant};

use crate::clock;

/// What other threads have for the window's.
struct Mail {
    due: Mutex<VecDeque<u64>>,
    /// Gets the window's thread out of its waiting.
    knock: Mutex<Option<Box<dyn Fn() + Send>>>,
    bell: Condvar,
}

impl Mail {
    fn add(&self, task: u64) {
        self.due.lock().unwrap().push_back(task);
        self.bell.notify_all();
        if let Some(knock) = self.knock.lock().unwrap().as_ref() { knock() }
    }
}

type Work = Pin<Box<dyn Future<Output = ()>>>;

struct Office {
    mail: Arc<Mail>,
    tasks: RefCell<rustc_hash::FxHashMap<u64, Option<Work>>>,
    next: Cell<u64>,
    /// The one that runs now.
    now: Cell<u64>,
    timers: RefCell<BinaryHeap<Reverse<(Instant, u64)>>>,
    wakers: RefCell<rustc_hash::FxHashMap<u64, Waker>>,
    soon: RefCell<VecDeque<Box<dyn FnOnce()>>>,
}

thread_local! {
    static OFFICE: Office = Office {
        mail: Arc::new(Mail { due: Mutex::default(), knock: Mutex::new(None), bell: Condvar::new() }),
        tasks: RefCell::default(), next: Cell::new(1), now: Cell::new(0), timers: RefCell::default(), wakers: RefCell::default(), soon: RefCell::default(),
    };
}

struct Bell { task: u64, mail: Arc<Mail> }

impl Wake for Bell {
    fn wake(self: Arc<Self>) { self.mail.add(self.task) }
    fn wake_by_ref(self: &Arc<Self>) { self.mail.add(self.task) }
}

/// Something that goes on. Letting go of it doesn't stop it, as in Swift.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Task(u64);

impl Task {
    pub fn cancel(&self) {
        let work = OFFICE.try_with(|office| office.tasks.borrow_mut().remove(&self.0));
        // Dropped out here, because what it holds may cancel others.
        drop(work);
    }

    pub fn is_over(&self) -> bool { OFFICE.with(|office| !office.tasks.borrow().contains_key(&self.0)) }
}

/// Holds one task at most: another one cancels it, and so does letting go of this.
#[derive(Default)]
pub struct TaskSlot(RefCell<Option<Task>>);

impl TaskSlot {
    pub fn new() -> TaskSlot { TaskSlot::default() }
    pub fn start(&self, work: impl Future<Output = ()> + 'static) { self.cancel(); let task = spawn(work); *self.0.borrow_mut() = Some(task); }
    pub fn cancel(&self) { let task = self.0.borrow_mut().take(); if let Some(task) = task { task.cancel() } }
    pub fn is_busy(&self) -> bool { self.0.borrow().as_ref().is_some_and(|task| !task.is_over()) }
}

impl Drop for TaskSlot { fn drop(&mut self) { self.cancel() } }

/// Starts something on the window's thread. Its first part runs with the next round, not at once.
pub fn spawn(work: impl Future<Output = ()> + 'static) -> Task {
    OFFICE.with(|office| {
        let id = office.next.replace(office.next.get() + 1);
        office.tasks.borrow_mut().insert(id, Some(Box::pin(work)));
        office.mail.add(id);
        Task(id)
    })
}

/// Runs something in the next round.
pub fn soon(work: impl FnOnce() + 'static) {
    OFFICE.with(|office| {
        office.soon.borrow_mut().push_back(Box::new(work));
        office.mail.add(0);
    })
}

/// For other threads: what `soon` is on the window's. Made on the window's thread and sent along.
#[derive(Clone)]
pub struct Door { mail: Arc<Mail>, letters: Arc<Mutex<VecDeque<Box<dyn FnOnce() + Send>>>> }

thread_local! { static LETTERS: Arc<Mutex<VecDeque<Box<dyn FnOnce() + Send>>>> = Arc::default(); }

impl Door {
    pub fn new() -> Door { Door { mail: OFFICE.with(|office| office.mail.clone()), letters: LETTERS.with(Arc::clone) } }
    /// Runs something on the window's thread.
    pub fn send(&self, work: impl FnOnce() + Send + 'static) {
        self.letters.lock().unwrap().push_back(Box::new(work));
        self.mail.add(0);
    }
}

impl Default for Door { fn default() -> Self { Door::new() } }

/// What gets the window's thread out of its waiting. The window sets it once.
pub fn set_knock(knock: impl Fn() + Send + 'static) { OFFICE.with(|office| *office.mail.knock.lock().unwrap() = Some(Box::new(knock))) }

/// When the next one that waits is due.
pub fn next_due() -> Option<Instant> { OFFICE.with(|office| office.timers.borrow().peek().map(|Reverse((at, _))| *at)) }

/// Whether there is anything to do at once.
pub fn is_due() -> bool {
    OFFICE.with(|office| !office.mail.due.lock().unwrap().is_empty()) || next_due().is_some_and(|at| at <= clock::now())
}

/// Something went wrong in a piece of work. Only that piece ends; the app goes on.
pub fn safely<R>(what: &str, work: impl FnOnce() -> R) -> Option<R> {
    match catch_unwind(AssertUnwindSafe(work)) {
        Ok(result) => Some(result),
        Err(reason) => { log::error!("{what} stopped: {}", words(&reason)); None }
    }
}

fn words(reason: &Box<dyn Any + Send>) -> String {
    reason.downcast_ref::<&str>().map(|text| text.to_string()).or_else(|| reason.downcast_ref::<String>().cloned()).unwrap_or_else(|| "unknown".into())
}

/// Runs everything that is due. Each task goes as far as it can. What they start meanwhile runs too, but never for longer than this round.
/// Returns whether anything ran.
pub fn run_due() -> bool {
    OFFICE.with(|office| {
        let mut ran = false;
        for _ in 0..8 {
            let now = clock::now();
            loop {
                let id = {
                    let mut timers = office.timers.borrow_mut();
                    match timers.peek() { Some(Reverse((at, _))) if *at <= now => timers.pop().map(|Reverse((_, id))| id), _ => None }
                };
                let Some(id) = id else { break };
                let waker = office.wakers.borrow_mut().remove(&id);
                if let Some(waker) = waker { waker.wake() }
            }
            let due = std::mem::take(&mut *office.mail.due.lock().unwrap());
            if due.is_empty() { break }
            ran = true;
            let letters = LETTERS.with(|letters| std::mem::take(&mut *letters.lock().unwrap()));
            for letter in letters { safely("a letter", letter); }
            let soon = std::mem::take(&mut *office.soon.borrow_mut());
            for work in soon { safely("work for the next round", work); }
            let mut seen = rustc_hash::FxHashSet::default();
            for id in due {
                if id == 0 || !seen.insert(id) { continue }
                let work = office.tasks.borrow_mut().get_mut(&id).and_then(Option::take);
                let Some(mut work) = work else { continue };
                let waker = Waker::from(Arc::new(Bell { task: id, mail: office.mail.clone() }));
                let before = office.now.replace(id);
                let is_over = safely("a task", || work.as_mut().poll(&mut Context::from_waker(&waker)).is_ready()).unwrap_or(true);
                office.now.set(before);
                let mut tasks = office.tasks.borrow_mut();
                let left = if is_over { tasks.remove(&id); Some(work) } else {
                    // Cancelled by itself meanwhile.
                    match tasks.get_mut(&id) { Some(place) => { *place = Some(work); None } None => Some(work) }
                };
                drop(tasks);
                drop(left);
            }
        }
        ran
    })
}

/// Waits until something is due, for tests and for running without a window. Returns whether there is.
pub fn wait(most: Duration) -> bool {
    let until = Instant::now() + most;
    loop {
        if is_due() { return true }
        let now = Instant::now();
        if now >= until { return false }
        let mut left = until - now;
        if let Some(at) = next_due() { left = left.min(at.saturating_duration_since(clock::now())) }
        let mail = OFFICE.with(|office| office.mail.clone());
        let due = mail.due.lock().unwrap();
        if due.is_empty() { drop(mail.bell.wait_timeout(due, left.max(Duration::from_micros(100)))) }
    }
}

/// Runs the thread's work until something is done. For tests and for running without a window.
pub fn run_until<R: 'static>(work: impl Future<Output = R> + 'static) -> R {
    let result = Rc::new(RefCell::new(None));
    let place = result.clone();
    spawn(async move { let value = work.await; *place.borrow_mut() = Some(value); });
    loop {
        run_due();
        if let Some(value) = result.borrow_mut().take() { return value }
        // The work is gone and left nothing. Waiting for it would never end.
        assert!(Rc::strong_count(&result) > 1, "the work stopped with a fault");
        wait(Duration::from_secs(1));
    }
}

/// Waits. Zero still lets others go first.
pub fn sleep(time: Duration) -> Sleep { Sleep { until: clock::now() + time, id: None, has_waited: false } }

/// In seconds.
pub fn seconds(time: f64) -> Sleep { sleep(Duration::from_secs_f64(time.max(0.0))) }

pub fn millis(time: u64) -> Sleep { sleep(Duration::from_millis(time)) }

pub fn sleep_until(at: Instant) -> Sleep { Sleep { until: at, id: None, has_waited: false } }

pub struct Sleep { until: Instant, id: Option<u64>, has_waited: bool }

impl Future for Sleep {
    type Output = ();
    fn poll(mut self: Pin<&mut Self>, context: &mut Context) -> Poll<()> {
        if self.has_waited && clock::now() >= self.until { return Poll::Ready(()) }
        self.has_waited = true;
        OFFICE.with(|office| {
            let id = *self.id.get_or_insert_with(|| office.next.replace(office.next.get() + 1));
            office.wakers.borrow_mut().insert(id, context.waker().clone());
            office.timers.borrow_mut().push(Reverse((self.until, id)));
        });
        Poll::Pending
    }
}

impl Drop for Sleep {
    fn drop(&mut self) {
        if let Some(id) = self.id { let _ = OFFICE.try_with(|office| office.wakers.borrow_mut().remove(&id)); }
    }
}

/// Lets everything else that is due go first.
pub fn yield_now() -> Sleep { sleep(Duration::ZERO) }

/// Ends with whichever is first. `None` when the time was up.
pub async fn within<T>(time: Duration, work: impl Future<Output = T>) -> Option<T> {
    let (mut work, mut end) = (Box::pin(work), Box::pin(sleep(time)));
    std::future::poll_fn(move |context| {
        if let Poll::Ready(value) = work.as_mut().poll(context) { return Poll::Ready(Some(value)) }
        end.as_mut().poll(context).map(|_| None)
    }).await
}

/// All of them, side by side.
pub async fn all<T>(works: impl IntoIterator<Item = impl Future<Output = T>>) -> Vec<T> {
    let mut works: Vec<_> = works.into_iter().map(|work| (Box::pin(work), None)).collect();
    std::future::poll_fn(move |context| {
        let mut is_over = true;
        for (work, value) in &mut works {
            if value.is_none() { match work.as_mut().poll(context) { Poll::Ready(found) => *value = Some(found), Poll::Pending => is_over = false } }
        }
        if is_over { Poll::Ready(works.iter_mut().map(|(_, value)| value.take().unwrap()).collect()) } else { Poll::Pending }
    }).await
}

struct Shared<T> { value: Option<T>, waker: Option<Waker>, is_lost: bool }

/// Takes work to another thread, and comes back with what it found. Cancelling it only stops the waiting.
///
/// The threads are a few that stay. Work that waits long, such as for the network, has its own ways.
pub async fn blocking<T: Send + 'static>(work: impl FnOnce() -> T + Send + 'static) -> T {
    let shared = Arc::new(Mutex::new(Shared { value: None, waker: None, is_lost: false }));
    let place = shared.clone();
    crew().send(Box::new(move || {
        let value = catch_unwind(AssertUnwindSafe(work));
        let mut place = place.lock().unwrap();
        match value {
            Ok(value) => place.value = Some(value),
            Err(reason) => { log::error!("work on another thread stopped: {}", words(&reason)); place.is_lost = true }
        }
        if let Some(waker) = place.waker.take() { waker.wake() }
    })).expect("the crew never leaves");
    std::future::poll_fn(move |context| {
        let mut place = shared.lock().unwrap();
        if let Some(value) = place.value.take() { return Poll::Ready(value) }
        if place.is_lost { panic!("the work on another thread stopped") }
        place.waker = Some(context.waker().clone());
        Poll::Pending
    }).await
}

type Job = Box<dyn FnOnce() + Send>;

fn crew() -> &'static mpsc::Sender<Job> {
    static CREW: OnceLock<mpsc::Sender<Job>> = OnceLock::new();
    CREW.get_or_init(|| {
        let (sender, jobs) = mpsc::channel::<Job>();
        let jobs = Arc::new(Mutex::new(jobs));
        let count = std::thread::available_parallelism().map_or(4, |count| count.get()).clamp(2, 8);
        for number in 0..count {
            let jobs = jobs.clone();
            std::thread::Builder::new().name(format!("crew {number}")).spawn(move || loop {
                let job = jobs.lock().unwrap().recv();
                match job { Ok(job) => job(), Err(_) => break }
            }).expect("a thread can be started");
        }
        sender
    })
}

/// Hands values from any thread to one place on the window's.
pub fn channel<T: Send + 'static>() -> (Sender<T>, Receiver<T>) {
    let line = Arc::new(Mutex::new(Line { values: VecDeque::new(), waker: None, senders: 1 }));
    (Sender(line.clone()), Receiver(line))
}

struct Line<T> { values: VecDeque<T>, waker: Option<Waker>, senders: usize }

pub struct Sender<T>(Arc<Mutex<Line<T>>>);
pub struct Receiver<T>(Arc<Mutex<Line<T>>>);

impl<T> Sender<T> {
    pub fn send(&self, value: T) {
        let mut line = self.0.lock().unwrap();
        line.values.push_back(value);
        if let Some(waker) = line.waker.take() { waker.wake() }
    }
}

impl<T> Clone for Sender<T> { fn clone(&self) -> Self { self.0.lock().unwrap().senders += 1; Sender(self.0.clone()) } }

impl<T> Drop for Sender<T> {
    fn drop(&mut self) {
        let mut line = self.0.lock().unwrap();
        line.senders -= 1;
        if line.senders == 0 && let Some(waker) = line.waker.take() { waker.wake() }
    }
}

impl<T> Receiver<T> {
    /// The next one, or `None` once nobody is left to send.
    pub async fn next(&mut self) -> Option<T> {
        std::future::poll_fn(|context| {
            let mut line = self.0.lock().unwrap();
            if let Some(value) = line.values.pop_front() { return Poll::Ready(Some(value)) }
            if line.senders == 0 { return Poll::Ready(None) }
            line.waker = Some(context.waker().clone());
            Poll::Pending
        }).await
    }

    pub fn try_next(&mut self) -> Option<T> { self.0.lock().unwrap().values.pop_front() }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_task_waits_and_goes_on() {
        let seen = Rc::new(RefCell::new(vec![]));
        let notes = seen.clone();
        spawn(async move {
            notes.borrow_mut().push("starts");
            sleep(Duration::from_secs(5)).await;
            notes.borrow_mut().push("goes on");
        });
        run_due();
        assert_eq!(*seen.borrow(), ["starts"]);
        clock::turn(Duration::from_secs(4));
        run_due();
        assert_eq!(seen.borrow().len(), 1);
        clock::turn(Duration::from_secs(2));
        run_due();
        assert_eq!(*seen.borrow(), ["starts", "goes on"]);
    }

    #[test]
    fn a_cancelled_task_lets_go_of_what_it_has() {
        let held = Rc::new(());
        let kept = held.clone();
        let slot = TaskSlot::new();
        slot.start(async move { sleep(Duration::from_secs(100)).await; drop(kept); });
        run_due();
        assert_eq!(Rc::strong_count(&held), 2);
        slot.start(async {});
        assert_eq!(Rc::strong_count(&held), 1);
    }

    #[test]
    fn work_comes_back_from_another_thread() {
        let here = std::thread::current().id();
        let (number, there) = run_until(blocking(|| (6 * 7, std::thread::current().id())));
        assert_eq!(number, 42);
        assert_ne!(here, there);
        assert_eq!(run_until(all((0..20).map(|number| blocking(move || number * 2)))), (0..20).map(|number| number * 2).collect::<Vec<_>>());
    }

    #[test]
    fn a_fault_ends_only_its_own_task() {
        let seen = Rc::new(Cell::new(false));
        let note = seen.clone();
        spawn(async { panic!("on purpose") });
        spawn(async move { note.set(true) });
        run_due();
        assert!(seen.get());
    }

    #[test]
    #[should_panic(expected = "stopped with a fault")]
    fn nobody_waits_for_work_that_is_gone() { run_until(async { panic!("on purpose") }) }

    #[test]
    fn time_runs_out() {
        assert_eq!(run_until(within(Duration::from_millis(5), sleep(Duration::from_secs(60)))), None);
        assert_eq!(run_until(within(Duration::from_secs(60), async { 1 })), Some(1));
    }

    #[test]
    fn a_line_from_other_threads() {
        let (sender, mut receiver) = channel();
        std::thread::spawn(move || for number in 0..3 { sender.send(number) });
        assert_eq!(run_until(async move { let mut all = vec![]; while let Some(number) = receiver.next().await { all.push(number) } all }), [0, 1, 2]);
    }
}
