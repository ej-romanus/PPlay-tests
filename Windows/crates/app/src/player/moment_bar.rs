//! Picture by picture, keeping one of them, and playing a part or all of the film again and again.

use pplay_logic::player::PictureFormat;
use pplay_logic::player::controls::{MomentWords, PlayerLayout};
use pplay_logic::player::touch::FilmKey;

use crate::player::{FilmTimeline, PanelBar, PlayerState, bar_close};
use crate::prelude::*;

pub struct MomentBar { pub state: Rc<PlayerState>, pub layout: PlayerLayout }

/// Done, and the controls stay for a while.
fn touches(state: &Rc<PlayerState>, act: impl Fn(&PlayerState) + 'static) -> impl Fn() + 'static { let state = state.clone(); move || { act(&state); state.touch() } }

fn wide(look: ButtonLook) -> ThemeButton { ThemeButton::new(look).height(46.0).padding(10.0).fills() }

fn choice(words: String, is_on: bool, act: impl Fn() + 'static) -> El {
    wide(if is_on { ButtonLook::Main } else { ButtonLook::Quiet }).button(act, hstack(5.0, els![chosen_tick(is_on, 16.0), text(words)]))
        .says(Says { role: Some(Role::Button), is_selected: is_on.then_some(true), is_whole: true, ..Says::default() })
}

impl MomentBar {
    fn formats(&self) -> El {
        let (state, now) = (self.state.clone(), PictureFormat::chosen(PictureFormat::known()));
        menu(move || {
            let is_hdr = pplay_base::untracked(|| state.model.is_hdr());
            PictureFormat::known().iter().map(|format| {
                let (state, format) = (state.clone(), *format);
                MenuItem::new(format.name(), move || { format.choose(); state.settings_changed() }).detail(format.note(is_hdr)).on(PictureFormat::chosen(PictureFormat::known()) == format)
            }).collect()
        }, move |cx, is_open| {
            ThemeButton::new(ButtonLook::Quiet).height(46.0).padding(14.0).face(cx, hstack(5.0, els![text(now.name()), icon(Icon::Down, 14.0)]), is_open)
                .says(Says { label: Some(tr!("File format").into()), value: Some(now.name().into()), role: Some(Role::Button), is_whole: true, ..Says::default() })
        }).fixed_size()
    }
}

impl View for MomentBar {
    fn body(&self, cx: &mut Cx) -> El {
        let (theme, state, layout, is_saving) = (cx.theme(), &self.state, self.layout, cx.state(|| false));
        state.setting_changes.get();
        let repeats = state.fingers.repeats.get();
        let timeline = || FilmTimeline { state: state.clone(), layout, teaches: false }.el();
        let bar = PanelBar::new(tr!("Repeat and frames"), state, layout).low();
        let saving = is_saving.get();
        let save = touches(state, move |state| {
            is_saving.set(true);
            // The one that is on the screen now, and not one that comes while it is made.
            if !state.model.paused.peek() { state.model.pause() }
            let (picture, fingers) = (state.picture.clone(), state.fingers.clone());
            state.model.take_picture(move |file| {
                is_saving.set(false);
                match file { Some(file) => picture.set(Some(file)), None => fingers.say(tr!("This frame couldn’t be saved")) }
            });
        });
        let frames = hstack(8.0, els![
            wide(ButtonLook::Quiet).button_repeating(touches(state, |state| state.model.step(-1)), caption(tr!("Previous frame"), Icon::Back, 19.0)),
            wide(ButtonLook::Quiet).button_repeating(touches(state, |state| state.model.step(1)), caption(tr!("Next frame"), Icon::Right, 19.0)),
        ]);
        let keeps = hstack(8.0, els![
            wide(ButtonLook::Quiet).button(save, caption(if saving { tr!("Saving") } else { tr!("Save this frame") }, Icon::Camera, 19.0)).disabled(saving),
            self.formats(),
        ]);
        let head = bar.head();
        bar.el(els![
            // To repeat a part its two ends have to be found.
            if layout.is_low() {
                // With its name in a row of its own it would also lie over the big buttons, and nothing could start the film.
                hstack(14.0, els![timeline(), bar_close(state)])
            } else {
                group(els![head, layout.is_compact().then(timeline)])
            },
            stack(if layout.is_compact() { Axis::Down } else { Axis::Across }, 8.0, Align::CENTER, els![frames, keeps]),
            hstack(8.0, els![
                choice(tr!("Repeat all"), state.model.repeats.get(), touches(state, |state| state.model.set_repeats(!state.model.repeats.peek()))),
                choice(MomentWords::button(repeats), repeats.is_some(), touches(state, |state| state.fingers.press(FilmKey::Loop))),
            ]),
            text(MomentWords::about(repeats)).lettering(14.0, Regular).fg(theme.muted).fixed(false, true),
        ])
    }
}
