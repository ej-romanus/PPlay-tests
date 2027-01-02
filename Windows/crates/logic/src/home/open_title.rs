//! Opens a title's page.

use crate::shell::TitleRef;
use std::rc::Rc;

/// Opens a title's page, out of the picture that was tapped when there is one. The view that holds the pages' path sets it.
/// - `Origin`: that picture and its place, which the pages know.
pub struct OpenTitle<Origin: 'static> { pub open: Rc<dyn Fn(TitleRef, Option<Origin>)> }

impl<Origin> Clone for OpenTitle<Origin> { fn clone(&self) -> Self { OpenTitle { open: self.open.clone() } } }
impl<Origin> Default for OpenTitle<Origin> { fn default() -> Self { OpenTitle { open: Rc::new(|_, _| {}) } } }

impl<Origin> OpenTitle<Origin> { pub fn open(&self, title: TitleRef, origin: Option<Origin>) { (self.open)(title, origin) } }
