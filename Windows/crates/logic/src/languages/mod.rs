//! Comparing words as people do, whatever their capitals and accents are. The sentences themselves are in `pplay_base::words`.

pub use pplay_base::order::{folded, standard_compare};

/// Whether one has the other in it, whatever their capitals and accents are.
pub fn standard_contains(text: &str, other: &str) -> bool { folded(text).contains(&folded(other)) }

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn accents_and_capitals_make_no_difference() {
        assert!(standard_contains("The Glass Régent", "regent") && standard_contains("ＡＢＣ", "abc") && !standard_contains("Glass", "glasses"));
    }
}
