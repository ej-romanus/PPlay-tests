//! Goes on with the search for a picture until one is there, or no place is left.

use std::rc::Rc;

use pplay_base::spawn;
use pplay_pictures::{PictureFinder, PictureSearch};
use pplay_ui::{Act, El, els, part, zstack};

/// - `content`: gets how far the search is, and what to call when nothing was at the address.
#[track_caller]
pub fn searched_picture<F: PictureFinder>(finder: &'static F, wanted: F::Wanted, content: impl Fn(&PictureSearch<F::Way>, Act) -> El + 'static) -> El {
    part(move |cx| {
        // Another title can take this one's place.
        let found = cx.state(|| None::<(F::Wanted, PictureSearch<F::Way>)>);
        let of = move |wanted: &F::Wanted, found: &Option<(F::Wanted, PictureSearch<F::Way>)>| found.as_ref().filter(|found| found.0 == *wanted).map(|found| found.1.clone());
        let search = found.with(|found| of(&wanted, found)).unwrap_or_else(|| finder.search(&wanted));
        let (asked, asking, missed) = (wanted.clone(), search.clone(), wanted.clone());
        let on_missing: Act = Rc::new(move || {
            let search = found.peek_with(|found| of(&missed, found)).unwrap_or_else(|| finder.search(&missed));
            if search.is_over() { return }
            let rest = search.without_address();
            found.set(Some((missed.clone(), rest.clone())));
            // Nowhere is left to ask, which is worth knowing the next time too.
            if rest.left.is_empty() { let wanted = missed.clone(); spawn(async move { let _ = finder.next(rest, &wanted).await; }); }
        });
        // One element, whichever the content is, so that the search goes on when that changes.
        zstack(els![content(&search, on_missing)]).task_id((wanted.clone(), search.is_asking()), move || {
            let (wanted, search) = (asked.clone(), asking.clone());
            async move { if search.is_asking() { let next = finder.next(search, &wanted).await; found.set(Some((wanted, next))) } }
        })
    })
}
