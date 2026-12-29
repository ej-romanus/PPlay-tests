//! Where the core's work runs: two threads, and one queue for saves.

use std::future::Future;
use std::io;
use std::sync::{Arc, Condvar, Mutex};
use std::time::{Duration, Instant};

use futures::channel::mpsc::{unbounded, UnboundedSender};
use futures::executor::ThreadPool;
use futures::future::BoxFuture;
use futures::{FutureExt, StreamExt};

pub struct Exec {
    pool: ThreadPool,
    saves: UnboundedSender<BoxFuture<'static, ()>>,
    running: Arc<Running>,
}

#[derive(Default)]
struct Running {
    count: Mutex<usize>,
    idle: Condvar,
}

/// One piece of unfinished work. Whatever it starts must be counted before it is dropped,
/// so the count only reaches zero when everything that follows from it is done too.
struct Job(Arc<Running>);

impl Job {
    fn new(running: &Arc<Running>) -> Self {
        *running.count.lock().unwrap_or_else(|held| held.into_inner()) += 1;
        Job(running.clone())
    }
}

impl Drop for Job {
    fn drop(&mut self) {
        let mut count = self.0.count.lock().unwrap_or_else(|held| held.into_inner());
        *count -= 1;
        if *count == 0 {
            self.0.idle.notify_all();
        }
    }
}

impl Exec {
    pub fn new() -> io::Result<Self> {
        let pool = ThreadPool::builder()
            .pool_size(2)
            .name_prefix("core-")
            .after_start(|_| prefer_the_viewer())
            .create()?;
        let (saves, mut queue) = unbounded::<BoxFuture<'static, ()>>();
        pool.spawn_ok(async move {
            while let Some(save) = queue.next().await {
                save.await;
            }
        });
        Ok(Exec { pool, saves, running: Arc::default() })
    }

    pub fn run(&self, work: impl Future<Output = ()> + Send + 'static) {
        let job = Job::new(&self.running);
        self.pool.spawn_ok(async move {
            work.await;
            drop(job);
        });
    }

    /// Runs after every save that was queued before it.
    pub fn save(&self, work: impl Future<Output = ()> + Send + 'static) {
        let job = Job::new(&self.running);
        let work = async move {
            work.await;
            drop(job);
        };
        let _ = self.saves.unbounded_send(work.boxed());
    }

    /// Waits until nothing is running. False if time ran out first.
    pub fn settle(&self, limit: Duration) -> bool {
        let deadline = Instant::now() + limit;
        let mut count = self.running.count.lock().unwrap_or_else(|held| held.into_inner());
        while *count > 0 {
            let Some(left) = deadline.checked_duration_since(Instant::now()) else {
                return false;
            };
            count = match self.running.idle.wait_timeout(count, left) {
                Ok((count, _)) => count,
                Err(held) => held.into_inner().0,
            };
        }
        true
    }
}

/// Someone is looking at the screen this work fills.
#[cfg(target_vendor = "apple")]
fn prefer_the_viewer() {
    unsafe {
        libc::pthread_set_qos_class_self_np(libc::qos_class_t::QOS_CLASS_USER_INITIATED, 0);
    }
}

#[cfg(not(target_vendor = "apple"))]
fn prefer_the_viewer() {}

#[cfg(test)]
mod tests {
    use super::*;
    use futures::channel::oneshot;

    #[test]
    fn saves_run_in_order_and_settling_waits_for_them() {
        let exec = Exec::new().unwrap();
        let seen = Arc::new(Mutex::new(vec![]));
        for number in 0..50 {
            let seen = seen.clone();
            exec.save(async move { seen.lock().unwrap().push(number) });
        }
        assert!(exec.settle(Duration::from_secs(5)));
        assert_eq!(*seen.lock().unwrap(), (0..50).collect::<Vec<_>>());
    }

    #[test]
    fn settling_gives_up_when_time_runs_out() {
        let exec = Exec::new().unwrap();
        let (sender, receiver) = oneshot::channel::<()>();
        exec.run(async move {
            let _ = receiver.await;
        });
        assert!(!exec.settle(Duration::from_millis(20)));
        sender.send(()).unwrap();
        assert!(exec.settle(Duration::from_secs(5)));
    }
}
