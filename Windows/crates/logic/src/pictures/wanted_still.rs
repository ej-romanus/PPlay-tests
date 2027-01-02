use crate::anime::AnimeIndex;
use crate::core::{AboutVideo, Episode, Url};
use pplay_base::dates::Date;

/// The episode that a picture is wanted for.
#[derive(Clone, Debug, PartialEq)]
pub struct WantedStill {
    /// The add-on's id, such as "tt12343534:2:1".
    pub id: String,
    pub name: String,
    pub season: Option<i64>,
    pub episode: Option<i64>,
    pub released: Option<Date>,
    /// Where the add-on says its picture is.
    pub given: Option<Url>,
    /// The series is drawn.
    pub is_drawn: bool,
}

impl WantedStill {
    pub fn of(episode: &Episode, genres: &[String]) -> WantedStill {
        WantedStill { id: episode.id.clone(), name: episode.title.clone(), season: episode.season, episode: episode.episode, released: episode.released,
                      given: episode.thumbnail.clone(), is_drawn: AnimeIndex::is_drawn(genres) }
    }

    pub fn of_video(video: &AboutVideo, genres: &[String]) -> WantedStill {
        WantedStill {
            id: video.id.clone(),
            name: video.title.clone(),
            season: video.season,
            episode: video.episode,
            released: None,
            given: video.thumbnail.clone(),
            is_drawn: AnimeIndex::is_drawn(genres),
        }
    }
}
