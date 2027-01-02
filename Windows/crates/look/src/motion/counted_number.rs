//! A large number that counts up once.

use std::cell::Cell;
use std::rc::Rc;

use pplay_base::{dates, exec::seconds};
use pplay_ui::{Align, Animation, Cx, El, Says, View, text, with_animation};

use crate::env::LookCx;
use crate::motion::rolls::digits;

/// The numbers on the way to one, each closer to the next, as something that comes to rest.
pub struct CountSteps;

impl CountSteps {
    /// Without the first one, and with the number at the end.
    /// - `part`: where it begins, 0 being nothing and 1 the number itself.
    pub fn to(number: i64, part: f64, most: usize) -> Vec<i64> {
        let start = CountSteps::first(number, part);
        if number <= start || most == 0 { return vec![number] }
        let mut found: Vec<i64> = vec![];
        for step in 1..=most {
            let left = 1.0 - step as f64 / most as f64;
            let next = if step == most { number } else { start + ((number - start) as f64 * (1.0 - left * left)).round() as i64 };
            // A small number has fewer.
            if next != *found.last().unwrap_or(&start) { found.push(next) }
        }
        found
    }
    pub fn first(number: i64, part: f64) -> i64 { (number as f64 * part).floor() as i64 }
}

/// A large number that counts up once, and afterwards only rolls on when it changes. It has the room of the whole number from the start,
/// so nothing beside it moves.
#[derive(Clone, Copy, PartialEq)]
pub struct CountedNumber {
    pub number: i64,
    /// Where it begins, from 0 to 1.
    pub from: f64,
    pub seconds: f64,
    pub most: usize,
    /// Before it begins, in seconds.
    pub delay: f64,
    /// It waits for this.
    pub is_wanted: bool,
    pub align: Align,
}

impl CountedNumber { pub fn new(number: i64) -> CountedNumber { CountedNumber { number, from: 0.0, seconds: 0.6, most: 10, delay: 0.0, is_wanted: true, align: Align::LEADING } } }

impl View for CountedNumber {
    fn body(&self, cx: &mut Cx) -> El {
        let (shown, has_counted, is_still, me) = (cx.state(|| None::<i64>), cx.keep(|| Cell::new(false)), cx.reduces_motion(), *self);
        let whole: Rc<str> = dates::number(self.number).into();
        let now: Rc<str> = dates::number(if is_still { self.number } else { shown.get().unwrap_or_else(|| CountSteps::first(self.number, self.from)) }).into();
        text(whole.clone()).monospaced_digit().hidden().overlay_at(self.align, digits(&now, cx.text().font.size).monospaced_digit())
            .says(Says { label: Some(whole), is_whole: true, ..Says::default() })
            .task_id((self.number, self.is_wanted), move || {
                let has_counted = has_counted.clone();
                async move {
                    if !me.is_wanted || is_still { return }
                    if has_counted.get() { if shown.peek() != Some(me.number) { with_animation(Animation::ease_out(0.3), || shown.set(Some(me.number))) } return }
                    let steps = CountSteps::to(me.number, me.from, me.most);
                    // Whoever goes away meanwhile finds the whole number later.
                    has_counted.set(true);
                    seconds(me.delay).await;
                    let time = me.seconds / steps.len() as f64;
                    for step in steps { with_animation(Animation::ease_out(time * 1.5), || shown.set(Some(step))); seconds(time).await }
                }
            })
    }
    fn same(&self, other: &Self) -> bool { self == other }
}
