//! The viewer's account: signing in, and what its pages say.

use pplay_base::tr;

/// What has to be put right in the form before it can be sent.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SignInProblem { Email, Again, Terms }

impl SignInProblem {
    /// The first one. The fields for a new account only count for that.
    pub fn first(email: &str, password: &str, again: &str, agrees: bool, is_new: bool) -> Option<SignInProblem> {
        let sides: Vec<&str> = email.trim_matches([' ', '\t']).split('@').collect();
        let has_place = sides.last().is_some_and(|place| place.split('.').filter(|part| !part.is_empty()).count() > 1);
        if sides.len() < 2 || sides[0].is_empty() || !has_place { return Some(SignInProblem::Email) }
        if !is_new { return None }
        if again != password { Some(SignInProblem::Again) } else if agrees { None } else { Some(SignInProblem::Terms) }
    }

    pub fn words(self) -> String {
        match self {
            SignInProblem::Email => tr!("That isn’t an email address."),
            SignInProblem::Again => tr!("The two passwords aren’t the same."),
            SignInProblem::Terms => tr!("Agree to the terms to go on."),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::SignInProblem::{self, *};

    #[test]
    fn one_problem_is_said_at_a_time() {
        for (email, again, agrees, is_new, expected) in [
            ("", "", false, false, Some(Email)), ("me@example", "", false, false, Some(Email)), ("@example.com", "", false, false, Some(Email)),
            ("me@example.com", "", false, false, None), (" me@example.com ", "right", true, true, None), ("me@example.com", "other", true, true, Some(Again)),
            ("me@example.com", "right", false, true, Some(Terms)),
        ] {
            assert_eq!(SignInProblem::first(email, "right", again, agrees, is_new), expected, "{email} {again}");
        }
    }
}
