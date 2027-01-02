//! Which buttons the player shows.

use pplay_logic::player::PlayerButton;

use crate::home::home_section;
use crate::player::{KEPT_BUTTONS, button_switches};
use crate::prelude::*;

/// Which buttons the player shows.
pub struct ButtonsPage { pub go_back: Option<Act> }

impl View for ButtonsPage {
    fn body(&self, _: &mut Cx) -> El {
        let has_kept = !KEPT_BUTTONS.get().is_empty();
        let all: Vec<PlayerButton> = PlayerButton::all().collect();
        let row = button_switches(PlayerButton::row().filter(|button| all.contains(button)), true);
        let top = button_switches(PlayerButton::TOP.into_iter().filter(|button| all.contains(button)), true);
        NamedPage { go_back: self.go_back.clone(), ..NamedPage::new(tr!("Player buttons"), els![
            home_section(tr!("Below the timeline"), card(row)).el(),
            home_section(tr!("At the top"), card(top)).el(),
            remark(tr!("An upright iPhone has room for six below the timeline. Whatever isn’t there is under More in the player. Holding a button is quicker than its panel: Speed goes back to normal, Audio & subtitles turns subtitles on or off, Picture shows the original, Chapters goes to the next one, and Sleep timer sets 30 minutes.")),
            has_kept.then(|| ThemeButton::new(ButtonLook::Quiet).button(|| KEPT_BUTTONS.set(String::new()), text(tr!("The usual ones"))).in_margins()),
        ]) }.el()
    }
}
