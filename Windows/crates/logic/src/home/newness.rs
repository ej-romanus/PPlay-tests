//! Whether a title is new.

use pplay_base::Date;
use std::cell::RefCell;

/// Whether a title came out so short a while ago that its poster says so.
pub struct Newness;

const DAYS: f64 = 45.0;

/// The first and the last day that count, both as "2026-03-08", and when that was worked out. Rows ask for each of their
/// posters, and dates in this form can be compared as they are.
struct Span { first: String, last: String, at: Date }

thread_local! { static SPAN: RefCell<Option<Span>> = const { RefCell::new(None) }; }

impl Newness {
    pub fn is_new(day: Option<&str>) -> bool {
        let Some(day) = day else { return false };
        let now = Date::now();
        SPAN.with_borrow_mut(|span| {
            if span.as_ref().is_none_or(|span| (span.at - now).abs() > 60.0 * 60.0) {
                let (first, last) = Newness::span(now);
                *span = Some(Span { first, last, at: now });
            }
            span.as_ref().is_some_and(|span| Newness::is_within(day, &span.first, &span.last))
        })
    }

    pub fn is_within(day: &str, first: &str, last: &str) -> bool { day >= first && day <= last }

    pub fn span(now: Date) -> (String, String) { ((now - DAYS * 24.0 * 60.0 * 60.0).iso_day(), now.iso_day()) }
}
