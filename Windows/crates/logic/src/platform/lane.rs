//! Work that waits for what came before it.

use crate::platform::Later;
use pplay_base::{channel, spawn};
use std::cell::{Cell, RefCell};
use std::collections::VecDeque;
use std::rc::Rc;

/// One after the other, in the order in which it was asked for. What was asked for happens also when nobody waits for it any more.
#[derive(Clone, Default)]
pub struct Lane(Rc<Inner>);

#[derive(Default)]
struct Inner { waiting: RefCell<VecDeque<Later<()>>>, is_busy: Cell<bool> }

struct Busy(Rc<Inner>);

impl Drop for Busy { fn drop(&mut self) { self.0.is_busy.set(false) } }

impl Lane {
    /// What it gives back is over when the work is.
    pub fn add<Work: Future<Output = ()> + 'static>(&self, work: Work) -> impl Future<Output = ()> + use<Work> {
        let (sender, mut done) = channel();
        self.0.waiting.borrow_mut().push_back(Box::pin(async move { work.await; sender.send(()) }));
        if !self.0.is_busy.replace(true) {
            let lane = self.0.clone();
            spawn(async move {
                // Also when something in it breaks, the next one begins again.
                let busy = Busy(lane);
                loop {
                    let Some(next) = busy.0.waiting.borrow_mut().pop_front() else { break };
                    next.await;
                }
            });
        }
        async move { done.next().await; }
    }

    /// Once everything that was asked for so far has happened.
    pub fn flush(&self) -> impl Future<Output = ()> { self.add(async {}) }
}
