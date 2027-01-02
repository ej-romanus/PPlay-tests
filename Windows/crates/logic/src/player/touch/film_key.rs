//! What a keyboard does with the film.

use pplay_base::tr;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum FilmKey {
    Play, Back, Forward, Louder, Quieter, Mute, Slower, Faster, Skip, LastChapter, NextChapter, Subtitles, Sound, Earlier, Later, Next, Episodes,
    Fill, Window, Frame, LastFrame, Loop, Statistics, Take, Close,
}

/// A key of the keyboard, by what is printed on it.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum KeyCap { Letter(char), Space, Left, Right, Up, Down, PageUp, PageDown, Return, Escape }

impl FilmKey {
    pub const ALL: [FilmKey; 25] = [
        FilmKey::Play, FilmKey::Back, FilmKey::Forward, FilmKey::Louder, FilmKey::Quieter, FilmKey::Mute, FilmKey::Slower, FilmKey::Faster, FilmKey::Skip,
        FilmKey::LastChapter, FilmKey::NextChapter, FilmKey::Subtitles, FilmKey::Sound, FilmKey::Earlier, FilmKey::Later, FilmKey::Next, FilmKey::Episodes,
        FilmKey::Fill, FilmKey::Window, FilmKey::Frame, FilmKey::LastFrame, FilmKey::Loop, FilmKey::Statistics, FilmKey::Take, FilmKey::Close,
    ];

    /// As a list of them says it.
    pub fn name(self) -> String {
        match self {
            FilmKey::Play => tr!("Play or pause"),
            FilmKey::Back => tr!("Skip back"),
            FilmKey::Forward => tr!("Skip forward"),
            FilmKey::Louder => tr!("Louder"),
            FilmKey::Quieter => tr!("Quieter"),
            FilmKey::Mute => tr!("Sound on or off"),
            FilmKey::Slower => tr!("Slower"),
            FilmKey::Faster => tr!("Faster"),
            FilmKey::Skip => tr!("Skip this part, or next subtitles"),
            FilmKey::LastChapter => tr!("Previous chapter"),
            FilmKey::NextChapter => tr!("Next chapter"),
            FilmKey::Subtitles => tr!("Subtitles on or off"),
            FilmKey::Sound => tr!("Next audio track"),
            FilmKey::Earlier => tr!("Subtitles earlier"),
            FilmKey::Later => tr!("Subtitles later"),
            FilmKey::Next => tr!("Next episode"),
            FilmKey::Episodes => tr!("Episodes"),
            FilmKey::Fill => tr!("Fill the screen, or show the whole picture"),
            FilmKey::Window => tr!("Picture in Picture"),
            FilmKey::Frame => tr!("Next frame"),
            FilmKey::LastFrame => tr!("Previous frame"),
            FilmKey::Loop => tr!("Repeat a part"),
            FilmKey::Statistics => tr!("Statistics"),
            FilmKey::Take => tr!("Use the button on the film"),
            FilmKey::Close => tr!("Close"),
        }
    }

    /// For the numbers, in the same list.
    pub fn tenths_name() -> String { tr!("To the middle, or 0 to 9 for a tenth") }
    /// For Escape while the screen is locked.
    pub fn unlock_name() -> String { tr!("Unlock the screen") }

    /// The first one is in the list.
    pub fn keys(self) -> &'static [KeyCap] {
        use KeyCap::Letter;
        match self {
            FilmKey::Play => &[KeyCap::Space, Letter('k')],
            FilmKey::Back => &[KeyCap::Left, Letter('j')],
            FilmKey::Forward => &[KeyCap::Right, Letter('l')],
            FilmKey::Louder => &[KeyCap::Up],
            FilmKey::Quieter => &[KeyCap::Down],
            FilmKey::Mute => &[Letter('m')],
            FilmKey::Slower => &[Letter('[')],
            FilmKey::Faster => &[Letter(']')],
            FilmKey::Skip => &[Letter('s')],
            FilmKey::LastChapter => &[KeyCap::PageUp],
            FilmKey::NextChapter => &[KeyCap::PageDown],
            FilmKey::Subtitles => &[Letter('v')],
            FilmKey::Sound => &[Letter('a')],
            FilmKey::Earlier => &[Letter('z')],
            FilmKey::Later => &[Letter('x')],
            FilmKey::Next => &[Letter('n')],
            FilmKey::Episodes => &[Letter('e')],
            FilmKey::Fill => &[Letter('f')],
            FilmKey::Window => &[Letter('p')],
            FilmKey::Frame => &[Letter('.')],
            FilmKey::LastFrame => &[Letter(',')],
            FilmKey::Loop => &[Letter('b')],
            FilmKey::Statistics => &[Letter('i')],
            FilmKey::Take => &[KeyCap::Return],
            FilmKey::Close => &[KeyCap::Escape],
        }
    }

    /// Goes on for as long as it is held.
    pub fn repeats(self) -> bool {
        matches!(self, FilmKey::Back | FilmKey::Forward | FilmKey::Louder | FilmKey::Quieter | FilmKey::Frame | FilmKey::LastFrame | FilmKey::Earlier | FilmKey::Later)
    }

    /// "7" goes to seven tenths of the film.
    pub fn tenth(key: KeyCap) -> Option<i64> { if let KeyCap::Letter(letter) = key { letter.to_digit(10).map(i64::from) } else { None } }

    pub fn of(key: KeyCap) -> Option<FilmKey> { FilmKey::ALL.into_iter().find(|one| one.keys().contains(&key)) }
}
