//! Pages that scroll.

use std::rc::Rc;

use pplay_ui::{Animation, Axis, El, EnvKey, Scroller, els, part, scroll, vstack};

use crate::env::LookCx;

/// Grows when the place around this page was clicked once more.
pub static TOP_CALLS: EnvKey<i64> = EnvKey::new(|| 0);
/// Moves the page that is around something, for what has to bring itself into view.
pub static PAGE_MOVER: EnvKey<Option<Scroller>> = EnvKey::new(|| None);
/// Grows when a page shows something else in the same place, such as the library in another order.
pub static TOP_JUMPS: EnvKey<i64> = EnvKey::new(|| 0);

/// A page that scrolls, and goes back to its top when its place is clicked once more.
/// - `is_first`: a page above the first one stays where it is.
#[track_caller]
pub fn page_scroll(is_first: bool, content: El) -> El {
    part(move |cx| {
        let page = cx.keep(Scroller::default);
        let (calls, jumps, is_still) = (*cx.env(&TOP_CALLS), *cx.env(&TOP_JUMPS), cx.reduces_motion());
        let (top, start): (Rc<Scroller>, Rc<Scroller>) = (page.clone(), page.clone());
        scroll(Axis::Down, vstack(0.0, els![content.clone()]).env(&PAGE_MOVER, Some((*page).clone()))).no_bar().scroller(&page).el()
            .on_change(calls, move |_, _| if is_first { top.to_start((!is_still).then_some(Animation::spring(0.45, 0.0))) })
            .on_change(jumps, move |_, _| start.to_start(None))
    })
}
