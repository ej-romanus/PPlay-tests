//! The font of subtitles, their colours and their edge.

use pplay_logic::player::look::SubtitleSettings;

use crate::player::{FontTiles, SetsLook, letter_colours, letter_steps};
use crate::prelude::*;
use crate::settings::subtitle_preview;

/// The font of subtitles, their colours and their edge.
pub struct LettersPage { pub is_anime: bool, pub go_back: Option<Act> }

impl View for LettersPage {
    fn body(&self, cx: &mut Cx) -> El {
        let is_anime = self.is_anime;
        let look = cx.state(|| SubtitleSettings::look(is_anime));
        let now = look.get();
        let set: SetsLook = Rc::new(move |next| look.set(next));
        let set_font = Rc::new(move |font| look.update(|one| one.font = font));
        NamedPage { go_back: self.go_back.clone(), ..NamedPage::new(tr!("Letters and colours"), els![
            subtitle_preview(now.clone()).in_margins(),
            FontTiles { font: now.font.clone(), set: set_font }.el().in_margins(),
            card(els![letter_colours(&now, &set).padding(14.0)]),
            card(els![letter_steps(&now, &set).padding(14.0)]),
            remark(tr!("You can add your own fonts as files. Right-click one to delete it. Choosing another style on the page before this one undoes your changes here, except the font.")),
        ]) }.el()
            .on_change(now, move |_, next| SubtitleSettings::keep(next, is_anime))
    }
}
