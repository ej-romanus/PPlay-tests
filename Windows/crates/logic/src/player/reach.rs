//! Whether anything comes in from the internet at all.

use std::time::Duration;

use pplay_base::exec::{TaskSlot, channel};
use pplay_base::net::{self, Ask, Cache, Method};

use crate::core::Url;

/// Whether anything comes in from the internet at all. Windows only knows whether there is a network, and a network can be there for minutes
/// without letting anything through. Then no source works, and none of them is to blame.
pub struct Reach;

impl Reach {
    /// PPlay asks the last two all the time. The first is there for exactly this question.
    const PLACES: [&'static str; 3] =
        ["https://www.apple.com/library/test/success.html", "https://v3-cinemeta.strem.io/manifest.json", "https://images.metahub.space"];
    pub const PATIENCE: Duration = Duration::from_secs(4);

    /// One answer is enough, whatever it says.
    pub async fn answers() -> bool { Reach::answers_from(Reach::PLACES.iter().filter_map(|place| Url::parse(place).ok()), Reach::PATIENCE).await }

    pub async fn answers_from(places: impl IntoIterator<Item = Url>, patience: Duration) -> bool {
        let (said, mut heard) = channel();
        // Whoever is still asked when the first has answered is let go of.
        let _asked: Vec<TaskSlot> = places.into_iter().map(|place| {
            let (slot, said) = (TaskSlot::new(), said.clone());
            slot.start(async move {
                let ask = Ask::get(place).method(Method::HEAD).timeout(patience).total(patience).cache(Cache::Ignore);
                said.send(net::fetch(ask).await.is_ok());
            });
            slot
        }).collect();
        drop(said);
        while let Some(answered) = heard.next().await { if answered { return true } }
        false
    }

    /// A film from a computer at home doesn't need the internet.
    pub fn is_needed(link: &Url) -> bool {
        let Some(host) = link.host_str().filter(|_| link.scheme() != "file").map(str::to_lowercase) else { return false };
        host.contains('.') && !host.ends_with(".local") && host.contains(char::is_alphabetic) && !host.contains(':')
    }
}
