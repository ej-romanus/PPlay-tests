//! Which player shows a film: what the viewer wants, what the film is, and what this device can show.

use std::sync::RwLock;

use pplay_base::{Settings, kept_enum, tr};

use crate::player::look::{FilmWish, Shaders};

kept_enum!(
    /// Which player the viewer wants. Saved, and the same for every film.
    pub enum PlayerPick { Automatic = "automatic", Apple = "apple", Mpv = "mpv" }
);

impl PlayerPick {
    pub const KEY: &'static str = "Player";

    pub fn saved() -> PlayerPick { Settings::text(PlayerPick::KEY).and_then(|raw| PlayerPick::from_raw(&raw)).unwrap_or(PlayerPick::Automatic) }
    pub fn save(self) { Settings::set(PlayerPick::KEY, self.raw()) }

    pub fn name(self) -> String {
        match self {
            PlayerPick::Automatic => tr!("Automatic"),
            PlayerPick::Apple => tr!("Apple’s player"),
            PlayerPick::Mpv => "mpv".to_owned(),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FilmCodec { H264, Hevc, Av1, Other }

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Light { Sdr, Pq, Hlg }

/// What the start of a file says about its video, or what its name promises.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Film {
    pub codec: FilmCodec,
    pub width: i64,
    pub height: i64,
    pub bits: i64,
    /// 4:2:0, like nearly every film.
    pub subsampled: bool,
    pub interlaced: bool,
    /// Its pictures may be stored in two halves, though the file doesn't say that it is interlaced. Somebody has to look at each one.
    pub is_halved: bool,
    /// 0 for none. An MKV's profile 7 is converted, so it counts as 8.
    pub dolby_profile: i64,
    pub light: Light,
    pub atmos: bool,
    /// Apple has no decoder for it. PPlay can decode it and store it again for Apple's player.
    pub is_redrawn: bool,
    /// A list of pieces that Apple's player reads by itself. What it shows is only known once it is open.
    pub is_playlist: bool,
    /// Stored lying on its side or on its head, with a note on how to turn it, as phones do.
    pub is_turned: bool,
}

impl Film {
    pub const fn new(codec: FilmCodec) -> Film {
        Film {
            codec, width: 1920, height: 1080, bits: 8, subsampled: true, interlaced: false, is_halved: false, dolby_profile: 0, light: Light::Sdr, atmos: false,
            is_redrawn: false, is_playlist: false, is_turned: false,
        }
    }

    pub fn is_hdr(&self) -> bool { self.light != Light::Sdr || self.dolby_profile > 0 }
    /// Only some devices have a decoder for it. A television may have none.
    pub fn is_deep_h264(&self) -> bool { self.codec == FilmCodec::H264 && self.bits == 10 && self.subsampled }
    /// These come as far with fewer bits.
    pub fn is_dense(&self) -> bool { matches!(self.codec, FilmCodec::Hevc | FilmCodec::Av1) }
}

/// What this device can show.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Screen {
    pub hdr: bool,
    pub dolby_vision: bool,
    pub decodes_av1: bool,
    /// H.264 with ten bits, as in much anime.
    pub decodes_deep_h264: bool,
}

impl Default for Screen {
    fn default() -> Screen { Screen { hdr: true, dolby_vision: true, decodes_av1: true, decodes_deep_h264: false } }
}

static CURRENT: RwLock<Option<Screen>> = RwLock::new(None);

impl Screen {
    /// What the window and the graphics card said, or as most devices are while they haven't.
    pub fn current() -> Screen { CURRENT.read().ok().and_then(|screen| *screen).unwrap_or_default() }

    /// For who draws: it knows the screen and its decoders.
    pub fn is_now(screen: Screen) { if let Ok(mut now) = CURRENT.write() { *now = Some(screen) } }
}

/// Apple's player is for what only it does in full: Dolby Vision, HDR, Dolby Atmos and DTS:X. It also takes less power, and since
/// small films are enlarged closer to the original there than in mpv, it gets every ordinary film too. mpv plays what it can't.
pub struct PlayerChooser;

impl PlayerChooser {
    pub fn uses_apple(film: &Film, screen: &Screen, pick: PlayerPick, wish: &FilmWish) -> bool {
        // Playlists were made for Apple's player. Only there do they change size with the connection, too. Their sound comes as it is.
        if film.is_playlist { return pick == PlayerPick::Apple || pick != PlayerPick::Mpv && !wish.needs_mpv && !wish.moves_sound }
        // That costs a little power, so while it is scarce only for the network for anime, which the viewer chose, and where the screen is large
        // enough for it. Every device can store 1080p in time, but not every one 4K as well.
        if film.is_redrawn {
            let is_easy = !film.is_hdr() && film.width * film.height <= 1920 * 1200;
            return pick == PlayerPick::Apple || pick == PlayerPick::Automatic && is_easy && !wish.needs_mpv
                && (!wish.saves_power || wish.upscales && Shaders::may_upscale_anime(*film, wish.screen));
        }
        if pick == PlayerPick::Mpv || !PlayerChooser::plays(film, screen) { return false }
        if pick == PlayerPick::Apple || film.atmos { return true }
        if film.is_hdr() { return screen.dolby_vision && [5, 7, 8].contains(&film.dolby_profile) || screen.hdr && film.light != Light::Sdr }
        !wish.needs_mpv && !(film.is_halved && wish.saves_power)
    }

    fn plays(film: &Film, screen: &Screen) -> bool {
        // Profile 5 has colours of its own. Anything that doesn't know them shows purple and green.
        if !film.subsampled || film.interlaced || film.dolby_profile == 5 && !screen.dolby_vision { return false }
        match film.codec {
            FilmCodec::H264 => film.bits == 8 || film.is_deep_h264() && screen.decodes_deep_h264,
            FilmCodec::Hevc => film.bits <= 10,
            FilmCodec::Av1 => film.bits <= 10 && screen.decodes_av1,
            FilmCodec::Other => false,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use pplay_draw::geom::size;

    const H264: Film = Film::new(FilmCodec::H264);
    const HEVC: Film = Film { bits: 10, ..Film::new(FilmCodec::Hevc) };
    const AV1: Film = Film { bits: 10, light: Light::Pq, ..Film::new(FilmCodec::Av1) };
    const OTHER: Film = Film::new(FilmCodec::Other);
    const WISH: FilmWish = FilmWish { draws: false, needs_mpv: false, moves_sound: false, saves_power: false, upscales: false, screen: size(0.0, 0.0) };

    fn best() -> Screen { Screen::default() }
    fn hdr() -> Screen { Screen { dolby_vision: false, ..best() } }
    fn plain() -> Screen { Screen { hdr: false, dolby_vision: false, ..best() } }
    fn picked(film: Film, screen: Screen, pick: PlayerPick) -> bool { PlayerChooser::uses_apple(&film, &screen, pick, &WISH) }
    fn apple(film: Film, screen: Screen) -> bool { picked(film, screen, PlayerPick::Automatic) }
    fn wished(film: Film, wish: FilmWish) -> bool { PlayerChooser::uses_apple(&film, &best(), PlayerPick::Automatic, &wish) }

    #[test]
    fn dolby_vision_on_its_screen() { for dolby_profile in [5, 7, 8] { assert!(apple(Film { dolby_profile, light: Light::Pq, ..HEVC }, best())) } }

    #[test]
    fn profile_5_needs_its_screen() {
        let film = Film { dolby_profile: 5, light: Light::Pq, ..HEVC };
        assert!(!apple(film, hdr()) && !picked(film, plain(), PlayerPick::Apple));
    }

    #[test]
    fn hdr_on_an_hdr_screen() {
        for light in [Light::Pq, Light::Hlg] { assert!(apple(Film { light, ..HEVC }, hdr()) && !apple(Film { light, ..HEVC }, plain())) }
    }

    #[test]
    fn atmos_on_any_screen() { assert!(apple(Film { atmos: true, ..H264 }, plain())) }

    /// It costs less power there, and small films are enlarged closer to the original.
    #[test]
    fn ordinary_films_use_apples_player() {
        let (draws, saves_power, needs_mpv) = (FilmWish { draws: true, ..WISH }, FilmWish { saves_power: true, ..WISH }, FilmWish { needs_mpv: true, ..WISH });
        for film in [Film { width: 720, height: 576, ..H264 }, H264, Film { width: 3840, height: 2160, ..HEVC }] {
            assert!(wished(film, WISH) && wished(film, draws) && wished(film, saves_power));
            assert!(!picked(film, best(), PlayerPick::Mpv) && !PlayerChooser::uses_apple(&film, &best(), PlayerPick::Mpv, &draws));
            assert!(!wished(film, needs_mpv) && !wished(film, FilmWish { draws: true, ..needs_mpv }));
            assert!(PlayerChooser::uses_apple(&film, &best(), PlayerPick::Apple, &needs_mpv));
        }
        assert!(!apple(Film { bits: 10, ..H264 }, best()) && !apple(OTHER, best()));
        // Its pictures may have to be stored again, which costs power.
        let halved = Film { is_halved: true, ..H264 };
        assert!(wished(halved, WISH) && wished(halved, draws) && PlayerChooser::uses_apple(&halved, &best(), PlayerPick::Apple, &saves_power));
        assert!(!wished(halved, saves_power));
        // The converter moves the sound of every film that is one file.
        assert!(wished(H264, FilmWish { moves_sound: true, ..WISH }));
        // Nobody can show it as HDR here, so mpv turns it into an ordinary picture.
        assert!(!apple(Film { width: 3840, height: 2160, light: Light::Pq, ..HEVC }, plain()));
    }

    #[test]
    fn never_what_apples_player_cannot_show() {
        for film in [Film { bits: 8, subsampled: false, light: Light::Pq, atmos: true, ..HEVC }, Film { bits: 12, light: Light::Pq, atmos: true, ..HEVC },
                     Film { bits: 10, atmos: true, ..H264 }, Film { interlaced: true, atmos: true, ..H264 }, Film { atmos: true, ..OTHER }] {
            assert!(!apple(film, best()) && !picked(film, best(), PlayerPick::Apple), "{film:?}");
        }
    }

    #[test]
    fn av1_needs_hardware() { assert!(apple(AV1, best()) && !picked(AV1, Screen { decodes_av1: false, ..best() }, PlayerPick::Apple)) }

    /// Not every device can. PPlay tries it out.
    #[test]
    fn ten_bits_of_h264_need_the_chip_too() {
        let (film, able) = (Film { bits: 10, ..H264 }, Screen { decodes_deep_h264: true, ..best() });
        assert!(!apple(film, best()) && apple(film, able) && picked(film, able, PlayerPick::Apple) && !picked(film, able, PlayerPick::Mpv));
        // Nine bits, or more colour, is something else.
        assert!(!apple(Film { bits: 9, ..H264 }, able) && !apple(Film { bits: 10, subsampled: false, ..H264 }, able));
    }

    /// It costs power, so not while that is scarce.
    #[test]
    fn stores_pictures_again_that_apples_player_does_not_know() {
        let film = Film { is_redrawn: true, ..OTHER };
        assert!(picked(film, best(), PlayerPick::Apple) && apple(film, best()) && !picked(film, best(), PlayerPick::Mpv));
        assert!(!wished(film, FilmWish { saves_power: true, ..WISH }));
    }

    /// Anime in ten bits of H.264, with Anime4K.
    #[test]
    fn stores_pictures_again_where_shaders_are_drawn_over_them() {
        let (film, wish) = (Film { bits: 10, is_redrawn: true, ..H264 }, FilmWish { draws: true, ..WISH });
        assert!(wished(film, wish) && !PlayerChooser::uses_apple(&film, &best(), PlayerPick::Mpv, &wish));
        assert!(!wished(Film { width: 3840, height: 2160, is_redrawn: true, ..OTHER }, wish), "4K is too much for some devices");
        assert!(!wished(Film { light: Light::Pq, is_redrawn: true, ..OTHER }, wish));
        assert!(!wished(film, FilmWish { needs_mpv: true, ..wish }) && !wished(film, FilmWish { saves_power: true, ..wish }));
        // A saver leaves the network for anime, which was chosen, but only where it can take the film and the screen is large enough.
        let chosen = |w: f64, h: f64| FilmWish { saves_power: true, upscales: true, screen: size(w, h), ..wish };
        assert_eq!(wished(film, chosen(2752.0, 2064.0)), Shaders::can_upscale_anime(film));
        assert!(!wished(Film { height: 1200, ..film }, chosen(2752.0, 2064.0)));
        for (width, height) in [(2556.0, 1179.0), (2622.0, 1206.0), (2796.0, 1290.0), (0.0, 0.0)] { assert!(!wished(film, chosen(width, height)), "{height}") }
        // A smaller film gets larger there.
        let small = Film { width: 1280, height: 720, ..film };
        assert_eq!(wished(small, chosen(2556.0, 1179.0)), Shaders::can_upscale_anime(small));
    }

    #[test]
    fn playlists_are_for_apples_player() {
        let list = Film { is_playlist: true, ..OTHER };
        assert!(apple(list, best()) && picked(list, plain(), PlayerPick::Apple) && !picked(list, best(), PlayerPick::Mpv));
        assert!(!wished(list, FilmWish { needs_mpv: true, ..WISH }) && !wished(list, FilmWish { moves_sound: true, ..WISH }));
    }

    #[test]
    fn a_pick_of_mpv_always_wins() {
        assert!(!picked(Film { dolby_profile: 8, light: Light::Pq, atmos: true, ..HEVC }, best(), PlayerPick::Mpv));
    }
}
