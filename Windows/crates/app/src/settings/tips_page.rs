//! What PPlay can do that nothing on screen tells.

use pplay_logic::player::touch::FilmKey;

use crate::home::home_section;
use crate::prelude::*;

/// What PPlay can do that nothing on screen tells.
pub struct TipsPage { pub go_back: Option<Act> }

impl View for TipsPage {
    fn body(&self, _: &mut Cx) -> El {
        let mut film = vec![
            (tr!("Space"), tr!("Play or pause")),
            (tr!("Left and right arrows"), tr!("Skip")),
            (tr!("Up and down arrows"), tr!("Louder and quieter")),
            (tr!("Two fingers on the trackpad"), tr!("Up and down for the volume, across through the film")),
        ];
        for key in [
            FilmKey::Close, FilmKey::Mute, FilmKey::Subtitles, FilmKey::Sound, FilmKey::Skip, FilmKey::Next, FilmKey::Episodes, FilmKey::Fill, FilmKey::Window,
            FilmKey::Slower, FilmKey::Faster,
        ] {
            let cap = match key.keys()[0] {
                pplay_logic::player::touch::KeyCap::Letter(letter) => letter.to_uppercase().to_string(),
                pplay_logic::player::touch::KeyCap::Space => tr!("Space"),
                pplay_logic::player::touch::KeyCap::Escape => "Esc".to_owned(),
                other => format!("{other:?}"),
            };
            film.push((cap, key.name()));
        }
        let titles = vec![
            (tr!("Right-click a poster"), tr!("Play it, add it to your library, mark it as watched or hide it from Home")),
            (tr!("Right-click an episode"), tr!("Choose its source, or mark everything up to there as watched")),
            (tr!("Right-click a source"), tr!("Download it, or read what its symbols mean")),
            (tr!("The arrow in Continue watching"), tr!("Continues right away. The rest of the card opens the page")),
            (tr!("Click the artwork on a title’s page"), tr!("Shows all of it, without words or buttons")),
            (tr!("Tap a name on a title’s page"), tr!("Everything else that person made or played in")),
        ];
        let search = vec![
            (tr!("Describe it"), tr!("“Korean thrillers from the 2010s” or “funny films under 90 minutes”")),
            (tr!("Ask for more of the same"), tr!("“Films like” and then a name you know")),
            (tr!("Paste a link"), tr!("A web address or a magnet link plays right from the search field")),
        ];
        NamedPage { go_back: self.go_back.clone(), ..NamedPage::new(tr!("Tips"), els![
            group_card(tr!("In a film"), film),
            group_card(tr!("Titles"), titles),
            group_card(tr!("Search"), search),
        ]) }.el()
    }
}

fn group_card(name: String, tips: Vec<(String, String)>) -> El {
    let rows = tips.into_iter().map(|(head, note)| {
        line_words(head, note).lettering(16.0, Medium).fixed(false, true)
            .flex(Flexible { max_w: Some(INF), min_h: Some(54.0), align: Align::LEADING, ..flexible() })
            .pad_x(14.0).pad_y(9.0).says(Says { is_whole: true, ..Says::default() })
    });
    home_section(name, card(ruled(rows))).el()
}
