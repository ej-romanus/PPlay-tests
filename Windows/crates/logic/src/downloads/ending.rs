use pplay_base::channel;
use pplay_base::exec::Sender;
use std::cell::{Cell, RefCell};
use std::rc::Rc;

/// The end of something that others can wait for, however many they are and however late they come. On the window's thread.
#[derive(Default)]
pub struct Ending { is_over: Cell<bool>, waiting: RefCell<Vec<Sender<()>>> }

impl Ending {
    pub fn new() -> Rc<Ending> { Rc::default() }

    pub fn end(&self) {
        self.is_over.set(true);
        for one in self.waiting.take() { one.send(()) }
    }

    pub async fn wait(&self) {
        if self.is_over.get() { return }
        let (sender, mut done) = channel();
        self.waiting.borrow_mut().push(sender);
        done.next().await;
    }
}
