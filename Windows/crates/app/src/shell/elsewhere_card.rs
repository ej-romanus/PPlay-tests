//! What was watched on another device last, to go on with it here.

use pplay_logic::home::{HomeKept, HomeShelf};
use pplay_logic::shell::{Elsewhere, ElsewhereTurn};

use crate::prelude::*;
use crate::shell::short_card;

/// On Home: goes on where the other device stopped.
pub struct ElsewhereCard;

impl View for ElsewhereCard {
    fn body(&self, _: &mut Cx) -> El {
        let Some(title) = Elsewhere::shared().found() else { return empty() };
        // As it is now, with what Home knows about it.
        let kept = HomeShelf::shared().part(None).kept.with(|kept| kept.iter().find(|kept| *kept.id() == title.id).cloned()).unwrap_or_else(|| HomeKept { title: title.clone(), about: None });
        let words = kept.detail().map_or_else(|| tr!("You were watching it on another device."), |detail| tr!("%@. You were watching it on another device.", detail));
        short_card(Icon::Play, tr!("Continue %@", title.name), words)
            .act(tr!("Continue"), "", move || Stage::shared().play(&kept.next(), PlayWishes { about: Some(kept.film()), from_start: false }, Core::shared()))
            .close(|| Elsewhere::shared().close()).el()
    }
}

/// Looks at what the viewer is in the middle of, for that card. It shows nothing.
pub fn looks_elsewhere() -> El {
    part(|_| {
        let turn = ElsewhereTurn::now(Core::shared(), Stage::shared());
        empty().on_change_initial(turn, |_, now| Elsewhere::shared().turns(now))
    })
}
