//! Download on a title's page: how it stands, and what can be done about it.

use super::{TitleAct, TitleAction};
use crate::downloads::DownloadStep;
use pplay_base::tr;

/// The download of one film or episode, for its button or its line in a menu.
#[derive(Clone, Debug, Default)]
pub struct TitleDownload {
    /// "Download", or how it stands: `DownloadWords.action`.
    pub name: String,
    /// `None` when there is none.
    pub step: Option<DownloadStep>,
    /// How much of it is here: `DownloadWords.percent`.
    pub percent: Option<i64>,
    /// All downloads wait for something, such as a connection.
    pub is_held: bool,
    /// Its source is being looked for.
    pub is_asking: bool,
}

impl TitleDownload {
    pub fn action(self) -> TitleAction {
        let icon = match self.step {
            Some(DownloadStep::Done) => "check",
            Some(DownloadStep::Paused) => "hold",
            Some(DownloadStep::Failed) => "info",
            None | Some(DownloadStep::Waiting | DownloadStep::Running) => "drop",
        };
        TitleAction {
            is_on: self.step.is_some(), hint: if self.step.is_some() { tr!("Asks what to do with it") } else { String::new() },
            percent: self.percent.filter(|_| self.step == Some(DownloadStep::Running) && !self.is_held), is_on_its_way: self.is_asking,
            ..TitleAction::new(self.name, icon, 5, TitleAct::Download)
        }
    }
}

/// What can be done with a download that is there.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DownloadAnswer { Pause, PutFirst, Resume, Remove }

/// What the page asks about a download that is there.
pub struct DownloadQuestion;

impl DownloadQuestion {
    pub fn title(step: DownloadStep) -> String {
        match step {
            DownloadStep::Waiting | DownloadStep::Running => tr!("This is still downloading"),
            DownloadStep::Paused => tr!("This download is paused"),
            DownloadStep::Failed => tr!("This download failed"),
            DownloadStep::Done => tr!("Remove this download?"),
        }
    }

    /// The last one takes something away.
    /// - `waits_behind`: others come before it.
    pub fn answers(step: DownloadStep, waits_behind: bool) -> Vec<(DownloadAnswer, String)> {
        let mut answers = match step {
            DownloadStep::Waiting | DownloadStep::Running => vec![(DownloadAnswer::Pause, tr!("Pause"))],
            DownloadStep::Paused => vec![(DownloadAnswer::Resume, tr!("Resume"))],
            DownloadStep::Failed => vec![(DownloadAnswer::Resume, tr!("Try again"))],
            DownloadStep::Done => vec![],
        };
        if waits_behind && matches!(step, DownloadStep::Waiting | DownloadStep::Running) { answers.push((DownloadAnswer::PutFirst, tr!("Download this next"))) }
        answers.push((DownloadAnswer::Remove, if step == DownloadStep::Done { tr!("Remove download") } else { tr!("Stop and remove") }));
        answers
    }

    /// - `now`: why it failed, `DownloadWords.now`.
    /// - `size`: how much room it takes, `DownloadWords.size`.
    pub fn message(step: DownloadStep, full_name: &str, now: &str, size: &str) -> String {
        match step {
            DownloadStep::Failed => now.to_owned(),
            DownloadStep::Done => tr!("%@ takes up %@.", full_name, size),
            _ => full_name.to_owned(),
        }
    }
}
