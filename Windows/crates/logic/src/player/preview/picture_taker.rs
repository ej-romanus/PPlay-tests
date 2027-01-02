//! Makes small pictures of a film.

use crate::core::Url;
use crate::platform::Later;
use crate::player::{PlaybackSettings, PlayerItem};
use pplay_draw::Picture;
use std::rc::Rc;

pub trait PictureTaker {
    /// `None` if there is none of this place. It works away from the window's thread.
    fn picture(&self, second: i64) -> Later<Option<Picture>>;
    fn stop(&self);
}

/// Which films have them. The usual taker is the engine's: a decoder of its own, away from the window's thread.
pub struct FilmPictures;

impl FilmPictures {
    /// Not for a torrent, where a second reader takes from the first, nor for a list of parts, which can be a channel.
    pub fn has(item: &PlayerItem) -> bool { PlaybackSettings::shows_pictures() && item.magnet.is_none() && can_be_read(&item.url) }

    /// - `open`: makes the engine's.
    pub fn of(item: &PlayerItem, open: impl FnOnce(&PlayerItem) -> Option<Rc<dyn PictureTaker>>) -> Option<Rc<dyn PictureTaker>> {
        if FilmPictures::has(item) { open(item) } else { None }
    }
}

fn can_be_read(url: &Url) -> bool {
    let ending = url.path().rsplit('/').next().and_then(|name| name.rsplit_once('.')).map_or("", |(_, ending)| ending);
    ["http", "https", "file"].contains(&url.scheme()) && !["m3u8", "mpd"].iter().any(|one| ending.eq_ignore_ascii_case(one))
}
