//! What the card in the corner says while an episode ends, and the page after it.

use pplay_base::dates::spelled;
use pplay_base::{InWords, tr};

use super::NextCard;

pub struct UpNextCard;

/// Which one is there. The seconds count on without a fade.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CardKind { Nothing = 0, Card = 1, Asking = 2, Line = 3, Over = 4 }

/// What the player's card and the page at the end ask of what is shown.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct NextShown<'a> {
    /// There is a next one, and no source has it.
    pub lacks_next: bool,
    /// "Next episode", or whatever it is.
    pub next_name: &'a str,
    /// A film of the queue comes next.
    pub goes_to_film: bool,
}

impl UpNextCard {
    /// - `has_more`: there are titles to suggest once nothing follows.
    pub fn kind(card: Option<NextCard>, has_more: bool, shows_controls: bool) -> CardKind {
        match card {
            None => CardKind::Nothing,
            Some(card @ NextCard::Next { .. }) => if card.is_small() { CardKind::Line } else { CardKind::Card },
            Some(NextCard::Asking { .. }) => CardKind::Asking,
            Some(NextCard::Over { stands_alone }) => if has_more && (shows_controls || stands_alone) { CardKind::Over } else { CardKind::Nothing },
        }
    }

    /// The line that grows into a card says the same, so that isn't said aloud again.
    pub fn is_news(before: CardKind, now: CardKind) -> bool { before == now || before as u8 % 2 == 0 || now as u8 % 2 == 0 }

    pub fn name(showing: Option<NextShown>) -> String {
        match showing {
            None => tr!("Next episode"),
            Some(showing) if showing.lacks_next => tr!("No source yet"),
            Some(showing) => showing.next_name.to_owned(),
        }
    }

    /// For someone who doesn't see it.
    /// - `next`: the name of the next one.
    pub fn spoken(card: Option<NextCard>, kind: CardKind, next: Option<&str>) -> Option<String> {
        match card? {
            NextCard::Next { seconds: Some(seconds), .. } => Some(tr!("Next, %@. Starts in %lld seconds", next?, count = seconds)),
            NextCard::Next { seconds: None, .. } => Some(tr!("Next, %@", next?)),
            NextCard::Asking { .. } => Some(tr!("Still watching?")),
            NextCard::Over { .. } => (kind != CardKind::Nothing).then(|| tr!("What to watch next")),
        }
    }

    /// - `name`: as `name` has it, or `None` for "Next episode".
    pub fn words(seconds: Option<i64>, name: Option<&str>) -> String {
        match seconds {
            Some(seconds) => tr!("Next in %lld seconds", count = seconds),
            None => name.map_or_else(|| tr!("Next episode"), str::to_owned),
        }
    }

    /// "Three episodes have played without a touch."
    pub fn asking(episodes: i64) -> String {
        if episodes <= 1 { return tr!("This episode played without a touch.") }
        tr!("%@ episodes have played without a touch.", spelled(episodes).as_heading())
    }

    /// Beside the button that starts it.
    pub fn hide(is_in_credits: bool) -> String { if is_in_credits { tr!("Watch credits") } else { tr!("Hide") } }

    // MARK: The page once it is over

    /// Above the name of what comes next.
    pub fn end_label(is_asking: bool, showing: Option<NextShown>) -> String { if is_asking { tr!("Still watching?") } else { UpNextCard::name(showing) } }

    /// What the button there says.
    pub fn end_button(is_asking: bool, goes_to_film: bool) -> String {
        if is_asking { tr!("Keep watching") } else if goes_to_film { tr!("Play next film") } else { tr!("Play next episode") }
    }
}

/// Fills up from the left until the next episode starts by itself.
pub struct NextButton;

impl NextButton {
    /// How much of it is filled at the end of the second that runs. It only ever grows.
    /// - `seconds`: `None` when it waits for a touch.
    /// - `whole`: the most there were.
    pub fn part(seconds: Option<i64>, whole: i64) -> f64 { seconds.map_or(1.0, |seconds| 1.0 - (seconds - 1) as f64 / whole.max(seconds).max(1) as f64) }
}
