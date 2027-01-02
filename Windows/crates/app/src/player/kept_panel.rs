//! What the viewer once picked for this film or series, and starts with every time. Each can be forgotten.

use pplay_base::InWords;
use pplay_logic::player::PictureLook;
use pplay_logic::player::controls::{KeptPanel as Words, PlayerLayout, PlayerPanel};
use pplay_logic::player::tracks::KeptTracks;

use crate::player::{PanelShell, PlayerState, act_line, quiet};
use crate::prelude::*;

pub struct KeptPanel { pub state: Rc<PlayerState>, pub layout: PlayerLayout }

type Forgets = fn(&mut KeptTracks);

impl KeptPanel {
    fn line(&self, name: String, value: String, kept: State<KeptTracks>, change: Forgets, after: fn(&PlayerState)) -> El {
        let (state, label) = (self.state.clone(), tr!("Forget %@", name.in_sentence()));
        part(move |cx| {
            let state = state.clone();
            hstack(12.0, els![
                vstack(1.0, els![text(name.clone()).lettering(16.0, Medium), text(value.clone()).lettering(14.0, Regular).fg(cx.theme().muted)]).align(H::Leading).fill_width(H::Leading)
                    .says(Says { is_whole: true, ..Says::default() }),
                quiet(tr!("Forget"), 36.0, 14.0, move || { after(&state); forget(&state, kept, change) }).accessibility_label(label.clone()),
            ]).min_height(50.0)
        })
    }
}

fn forget(state: &PlayerState, kept: State<KeptTracks>, change: Forgets) {
    state.model.wishes.forget(change);
    kept.set(state.model.wishes.now().kept);
    state.touch();
}

impl View for KeptPanel {
    fn body(&self, cx: &mut Cx) -> El {
        let (theme, kept) = (cx.theme(), cx.state(|| self.state.model.wishes.now().kept));
        let (now, all) = (kept.get(), self.state.clone());
        let none = now == KeptTracks::default();
        let nothing: fn(&PlayerState) = |_| {};
        let line = |name: String, value: String, change: Forgets, after: fn(&PlayerState)| self.line(name, value, kept, change, after);
        PanelShell::new(tr!("Kept for this title"), &self.state, self.layout).note(Some(tr!("What you forget starts as usual the next time."))).back(tr!("audio and subtitles"), PlayerPanel::Tracks).el(els![
            vstack(0.0, els![
                none.then(|| text(tr!("Nothing. This title starts with your usual settings.")).lettering(16.0, Regular).fg(theme.muted).min_height(44.0)),
                now.sound.as_ref().map(|sound| line(tr!("Sound"), Words::track(sound), |kept| kept.sound = None, nothing)),
                now.hides_subtitles.then(|| line(tr!("Subtitles"), tr!("Off"), |kept| kept.hides_subtitles = false, nothing)),
                now.subtitles.as_ref().map(|subtitles| line(tr!("Subtitles"), Words::track(subtitles), |kept| kept.subtitles = None, nothing)),
                now.second.as_ref().map(|second| line(tr!("Second language"), Words::track(second), |kept| kept.second = None, nothing)),
                now.delay.as_ref().map(|delay| line(tr!("Subtitle timing"), Words::delay(delay), |kept| kept.delay = None, |state| state.model.set_subtitle_delay(0.0))),
                now.picture.as_ref().map(|picture| line(tr!("Picture"), Words::picture(picture), |kept| kept.picture = None, |state| state.model.set_picture(PictureLook::default()))),
                (!none).then(|| act_line(tr!("Forget all of it"), Icon::Close, "", move || {
                    let now = kept.peek();
                    if now.picture.is_some() { all.model.set_picture(PictureLook::default()) }
                    if now.delay.is_some() { all.model.set_subtitle_delay(0.0) }
                    forget(&all, kept, |kept| *kept = KeptTracks::default());
                })),
            ]).align(H::Leading),
        ])
    }
}
