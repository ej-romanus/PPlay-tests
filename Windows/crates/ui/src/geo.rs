//! Where things are, for those who have to know: Swift's `GeometryProxy`, and handles that can be asked later.

use std::cell::Cell;
use std::rc::{Rc, Weak};

use pplay_draw::{Insets, Rect, Size};

use crate::tree::{NodeId, TreeCell};

/// A place in the window, as it is now.
#[derive(Clone, Debug)]
pub struct Geo {
    pub size: Size,
    /// In the window: Swift's `frame(in: .global)`.
    pub global: Rect,
    /// In the part that is seen of the page that scrolls around it, from its upper left corner: Swift's `frame(in: .scrollView)`. The
    /// same as `global` where nothing scrolls.
    pub in_scroll: Rect,
    /// What can be seen of that page.
    pub scroll_size: Size,
    /// Of the window.
    pub window: Size,
    pub safe: Insets,
}

/// Says at any time where the element with `.placed(&…)` is.
#[derive(Clone, Default)]
pub struct Placed(pub(crate) Rc<Cell<Option<(NodeId, u32)>>>, pub(crate) Rc<std::cell::RefCell<Weak<TreeCell>>>, /// Where it was last, for whoever asks while views are built.
    pub(crate) Rc<Cell<Option<Rect>>>);

impl Placed {
    /// Where it is in the window, moved and scaled as it is seen. `None` while it isn't there.
    pub fn global(&self) -> Option<Rect> {
        let (id, age) = self.0.get()?;
        let tree = self.1.borrow().upgrade()?;
        let Ok(tree) = tree.try_borrow() else { return self.2.get() };
        tree.is_there(id, age).then(|| tree.global(id))
    }
    pub(crate) fn same(&self, other: &Placed) -> bool { Rc::ptr_eq(&self.0, &other.0) }
}
