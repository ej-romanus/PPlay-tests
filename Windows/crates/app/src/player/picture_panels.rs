//! What is done to the picture: a few ways to choose from, and what anime gets. All the rest is in `MorePicturePanel`.

use pplay_logic::player::controls::{AmountLine as Amount, BetweensNote, ColoursBar as Colours, GlowBar as Glow, LinesNote as Lines, PicturePanel as Words, PlayerLayout, PlayerPanel, StepLines, TrialWords};
use pplay_logic::player::look::{DolbyMode, FilmGrain, FilmRoom, HDRGlow, HDRLift, KnownTitle, PictureLook, PicturePreset, PictureSettings, PictureShape, PictureSteps, ShaderTrialRun, TrialState};

use crate::player::{CompareButton, PanelBar, PanelShell, PlayerState, act_line, anime_lines_slider, bar_close, panel_head, panel_parts, panel_switch, slider};
use crate::prelude::*;

pub struct PicturePanel { pub state: Rc<PlayerState>, pub layout: PlayerLayout, pub note: Option<String> }

impl View for PicturePanel {
    fn body(&self, cx: &mut Cx) -> El {
        let (state, _) = (&self.state, self.state.setting_changes.get());
        let look = state.model.choices.with(|choices| choices.picture.clone());
        let preset = look.preset.unwrap_or_else(PictureSettings::preset);
        // The lines that were there when the panel opened, so that none moves away under a hand.
        let few = cx.keep(|| few(state, &look, Some(preset)));
        // What the button "for every film" did. Out here, because the lines are laid out twice, once for a panel that scrolls.
        let said = cx.keep(|| Signal::new(None::<DoneForAll>));
        let mut first = els![PictureStatus { state: state.clone() }];
        first.extend(few.iter().map(|one| preset_line(state, *one, &look, *one == preset)));
        let is_usual = look.is_plain_apart_from_preset() && PictureSettings::steps().are_automatic();
        let opens = state.clone();
        let second = els![
            state.model.can_upscale_anime().then(|| UpscaleLines { state: state.clone() }),
            act_line(tr!("More for the picture"), Icon::More, Words::changed(is_usual), move || opens.open_panel(PlayerPanel::MorePicture)),
            compare_lines(state),
            usual_lines(state, &look, &said),
        ];
        PanelShell::new(tr!("Picture"), state, self.layout).note(self.note.clone()).el(els![panel_parts(self.layout, 44.0, first, second)])
    }
}

/// Every other way to show the film, and each setting by itself. All but smoother motion and what counts for every film is kept for the film or series.
pub struct MorePicturePanel { pub state: Rc<PlayerState>, pub layout: PlayerLayout, pub note: Option<String> }

impl View for MorePicturePanel {
    fn body(&self, cx: &mut Cx) -> El {
        let (state, _) = (&self.state, self.state.setting_changes.get());
        let look = state.model.choices.with(|choices| choices.picture.clone());
        let preset = look.preset.unwrap_or_else(PictureSettings::preset);
        // Those of the panel before this one. Kept, because picking one of these can change which four those are.
        let few = cx.keep(|| few(state, &look, None));
        let (said, said_of_lift) = (cx.keep(|| Signal::new(None::<DoneForAll>)), cx.keep(|| Signal::new(None::<DoneForAll>)));
        let first = els![panel_head(tr!("Adjust")), AdjustLines { state: state.clone(), said: said_of_lift }];
        let mut second = els![panel_head(tr!("More presets"))];
        second.extend(Words::more(&few).map(|one| preset_line(state, one, &look, one == preset)));
        second.extend(els![shader_lines(state, &look).pad_top(18.0), usual_lines(state, &look, &said)]);
        PanelShell::new(tr!("More for the picture"), state, self.layout).note(self.note.clone()).back(tr!("picture"), PlayerPanel::Picture)
            .el(els![panel_parts(self.layout, 44.0, first, second)])
    }
}

fn few(state: &PlayerState, look: &PictureLook, chosen: Option<PicturePreset>) -> Vec<PicturePreset> {
    let wish = state.model.wishes.now();
    PicturePreset::few(look.kind(KnownTitle { is_anime: wish.is_anime, is_drawn: wish.is_drawn, imdb: wish.imdb.as_deref() }), chosen)
}

fn preset_line(state: &Rc<PlayerState>, preset: PicturePreset, look: &PictureLook, is_on: bool) -> El {
    let chooses = state.clone();
    about_line(preset.name(), Words::about(preset, look, state.model.is_anime()), is_on, move || {
        // Those are a list of their own.
        if preset == PicturePreset::Own { chooses.panel.set(Some(PlayerPanel::Shaders)) } else { chooses.model.change_picture(|look| look.preset = Some(preset)) }
        chooses.touch();
    }).id(preset.raw())
}

/// PPlay's network for anime, and how bold it draws.
struct UpscaleLines { state: Rc<PlayerState> }

impl View for UpscaleLines {
    fn body(&self, _: &mut Cx) -> El {
        // So that the panel follows the switch in Settings.
        let (state, model, _) = (self.state.clone(), &self.state.model, self.state.setting_changes.get());
        let (is_anime, upscales) = (model.is_anime(), model.choices.with(|choices| choices.picture.wants_upscaling(model.is_anime())));
        let changed = self.state.clone();
        vstack(0.0, els![
            panel_switch(
                if is_anime { tr!("Upscale anime") } else { tr!("Upscale cartoon") }, Some(Icon::Picture),
                if is_anime { tr!("Lines as sharp as if they had just been drawn. Older anime keeps its grain and its painted look.") }
                    else { tr!("Lines as sharp as if they had just been drawn, for this title only. Not meant for 3D animation.") },
                upscales, move |on| { state.model.set_upscaling(on); state.settings_changed() },
            ),
            if upscales && model.upscales_anime() {
                group(els![
                    anime_lines_slider(move || { changed.model.picture_settings_changed(); changed.settings_changed() }),
                    LinesNote { state: self.state.clone() },
                    small_words(tr!("For all anime and cartoons.")),
                ])
            } else {
                group(els![
                    // Or someone turns it off for one anime, and it is off for all.
                    is_anime.then(|| small_words(tr!("For all anime."))),
                    upscales.then(|| small_words(tr!("Not used right now. This film is shown at almost its own size, or there is no time for it on this device."))),
                ])
            },
        ]).align(H::Leading)
    }
}

/// What is set by itself, whatever the preset does.
struct AdjustLines { state: Rc<PlayerState>, said: Rc<Signal<Option<DoneForAll>>> }

impl View for AdjustLines {
    fn body(&self, _: &mut Cx) -> El {
        let (state, model, _) = (&self.state, &self.state.model, self.state.setting_changes.get());
        let look = model.choices.with(|choices| choices.picture.clone());
        let (colours, shapes, rooms, grains, noise, motion) = (state.clone(), state.clone(), state.clone(), state.clone(), state.clone(), state.clone());
        let (room, smooths) = (PictureSettings::room(), PictureSettings::smooths_motion());
        vstack(0.0, els![
            act_line(tr!("Colours"), Icon::Palette, Words::changed(look.colours.are_plain()), move || colours.open_panel(PlayerPanel::Colours)),
            pick_menu(tr!("Shape"), Some(Icon::Fill), PictureShape::ALL.to_vec(), look.shape, |shape| shape.name(), move |shape| {
                shapes.model.change_picture(|look| look.shape = shape);
                shapes.touch();
            }),
            model.has_rooms().then(|| group(els![
                pick_menu(tr!("Contrast"), Some(Icon::Contrast), FilmRoom::ALL.to_vec(), room, |room| room.name(), move |next| {
                    PictureSettings::ROOM.set(next);
                    rooms.model.picture_settings_changed();
                    rooms.settings_changed();
                }),
                small_words(room.about()),
            ])),
            model.has_grain().then(|| pick_menu(tr!("Film grain"), Some(Icon::Grain), FilmGrain::ALL.to_vec(), PictureSettings::grain(), |grain| grain.name(), move |next| {
                PictureSettings::GRAIN.set(next);
                grains.model.picture_settings_changed();
                grains.settings_changed();
            })),
            model.can_lift().then(|| lift_lines(state, &look, &self.said)),
            panel_switch(tr!("Less noise"), Some(Icon::Calm), "", look.reduces_noise, move |on| { noise.model.change_picture(|look| look.reduces_noise = on); noise.touch() }),
            model.can_smooth_motion().then(|| group(els![
                panel_switch(tr!("Smoother motion"), Some(Icon::Motion), "", smooths, move |on| {
                    PictureSettings::set_smooths_motion(on);
                    motion.model.picture_settings_changed();
                    motion.settings_changed();
                }),
                // They give way without a word, and come back after faster play.
                every_second({ let state = state.clone(); move |_| BetweensNote::words(state.model.leaves_out_betweens()).map_or_else(empty, small_words) }),
            ])),
        ]).align(H::Leading)
    }
}

/// An ordinary film in HDR.
fn lift_lines(state: &Rc<PlayerState>, look: &PictureLook, said: &Rc<Signal<Option<DoneForAll>>>) -> El {
    let (model, lifts, glows, all) = (&state.model, state.clone(), state.clone(), state.clone());
    let lift = model.lift();
    let done = said.clone();
    vstack(0.0, els![
        pick_menu(tr!("Show in HDR"), Some(Icon::Sun), HDRLift::ALL.to_vec(), lift, |lift| lift.name(), move |lift| { lifts.model.change_picture(|look| look.lift = Some(lift)); lifts.touch() }),
        Words::about_lift(lift, true).map(small_words),
        (lift != HDRLift::Off).then(|| act_line(tr!("HDR brightness"), Icon::Sun, Words::changed(model.glow().is_plain()), move || glows.open_panel(PlayerPanel::Glow))),
        match Words::lift_for_all(look) {
            Some(words) => quiet(words, 44.0, 16.0, move || { done.set(DoneForAll::new(Some(all.model.use_lift_for_all()), &all)); all.settings_changed() }).pad_y(4.0),
            None => done_line_for(said, look),
        },
    ]).align(H::Leading)
}

/// The viewer's own shaders and what belongs to them, for who knows what they want.
fn shader_lines(state: &Rc<PlayerState>, look: &PictureLook) -> El {
    let (shaders, steps, modes, model) = (state.clone(), state.clone(), state.clone(), &state.model);
    let dolby = PictureSettings::dolby();
    vstack(0.0, els![
        panel_head(tr!("Shaders")),
        act_line(PicturePreset::Own.name(), Icon::Code, Words::own_value(look, model.is_anime()), move || shaders.open_panel(PlayerPanel::Shaders)),
        act_line(tr!("Fine-tune the presets"), Icon::Gear, Words::changed(PictureSettings::steps().are_automatic()), move || steps.open_panel(PlayerPanel::Steps)),
        (model.is_dolby_vision() && !model.is_turned()).then(|| group(els![
            pick_menu(tr!("Dolby Vision"), Some(Icon::Sun), DolbyMode::ALL.to_vec(), dolby, |mode| mode.name(), move |mode| {
                Settings::set(PictureSettings::DOLBY, mode.raw());
                modes.model.picture_settings_changed();
                modes.settings_changed();
            }),
            small_words(if look.colours.are_plain() || dolby == DolbyMode::Hdr { dolby.about() } else { DolbyMode::Rebuilt.about() }),
        ])),
    ]).align(H::Leading)
}

/// Once something is different from usual: back to that, or the same for every film.
fn usual_lines(state: &Rc<PlayerState>, look: &PictureLook, said: &Rc<Signal<Option<DoneForAll>>>) -> El {
    let (usual, all, done) = (state.clone(), state.clone(), said.clone());
    vstack(0.0, els![
        (!look.is_plain()).then(|| hstack(8.0, els![
            quiet(tr!("As usual"), 44.0, 16.0, move || { usual.model.change_picture(|look| *look = PictureLook::default()); usual.touch() }),
            look.preset.is_some().then(|| quiet(tr!("Use for every film"), 44.0, 16.0, move || { done.set(DoneForAll::new(all.model.use_picture_for_all(), &all)); all.settings_changed() })),
        ]).pad_top(8.0)),
        done_line_for(said, look),
    ]).align(H::Leading)
}

/// What a button has done, for as long as nothing else was changed after it.
#[derive(Clone, PartialEq)]
struct DoneForAll { text: String, look: PictureLook }

impl DoneForAll {
    fn new(text: Option<String>, state: &PlayerState) -> Option<DoneForAll> { Some(DoneForAll { text: text?, look: state.model.choices.peek_with(|choices| choices.picture.clone()) }) }
}

fn done_line_for(said: &Signal<Option<DoneForAll>>, look: &PictureLook) -> El {
    match said.get() { Some(said) if said.look == *look => done_line(said.text), _ => empty() }
}

#[track_caller]
pub fn quiet(words: String, height: f64, padding: f64, act: impl Fn() + 'static) -> El { ThemeButton::new(ButtonLook::Quiet).height(height).padding(padding).button(act, text(words)) }

#[track_caller]
pub fn small_words(words: String) -> El { part(move |cx| text(words.clone()).lettering(13.0, Regular).fg(cx.theme().muted).fixed(false, true)) }

/// Says in a panel what the button that was here has done.
#[track_caller]
pub fn done_line(words: String) -> El {
    let told = words.clone();
    part(move |cx| {
        hstack(8.0, els![icon(Icon::Check, 16.0).guide(V::FirstBaseline, |size| size.h - 3.0), text(words.clone()).lettering(14.0, Regular).fixed(false, true)]).align(V::FirstBaseline)
            .fg(cx.theme().muted).pad_y(8.0).says(Says { is_whole: true, ..Says::default() })
    }).on_change_initial(told, |_, words| announce(words))
}

/// Made anew once a second, for what nobody tells of.
#[track_caller]
pub fn every_second(make: impl Fn(&mut Cx) -> El + 'static) -> El {
    let make = Rc::new(make);
    part(move |cx| {
        let (now, make) = (cx.state(|| 0_u32), make.clone());
        now.get();
        zstack(els![color(Color::CLEAR).height(0.0), make(cx)]).align(Align::LEADING).task(move || async move { loop { seconds(Words::LOOKS).await; now.update(|now| *now = now.wrapping_add(1)) } })
    })
}

/// What is on now and how hard that is. It looks again every second.
pub struct PictureStatus { pub state: Rc<PlayerState> }

impl View for PictureStatus {
    fn body(&self, cx: &mut Cx) -> El {
        let (theme, state, model, _) = (cx.theme(), self.state.clone(), &self.state.model, self.state.setting_changes.get());
        let easing = Words::easing(&model.picture_state.get(), model.is_anime());
        let (keeps, eases, words) = (state.clone(), state.clone(), state);
        vstack(8.0, els![
            every_second(move |cx| {
                let model = &words.model;
                let (now, is_anime) = (model.picture_now(), model.is_anime());
                vstack(2.0, els![now.words().map(text), Words::load_words(model.picture_load().as_ref(), true, &now, is_anime).map(|words| text(words).monospaced_digit())])
                    .align(H::Leading).lettering(14.0, Regular).fg(cx.theme().muted).fixed(false, true)
            }),
            (easing == Some(true)).then(|| quiet(tr!("Keep it on anyway"), 44.0, 16.0, move || { keeps.model.ease_off(false); keeps.settings_changed() })
                .accessibility_hint(tr!("The film may stutter. It counts for every film."))),
            (easing == Some(false)).then(|| group(els![
                text(tr!("Shaders stay on for every film, even if it stutters. Only heat takes some away.")).lettering(14.0, Regular).fg(theme.muted).fixed(false, true),
                quiet(tr!("Ease off again"), 44.0, 16.0, move || { eases.model.ease_off(true); eases.settings_changed() }),
            ])),
        ]).align(H::Leading)
    }
}

/// Says below the slider for lines when its network isn't what draws them.
struct LinesNote { state: Rc<PlayerState> }

impl View for LinesNote {
    fn body(&self, cx: &mut Cx) -> El {
        let (gave_way, state) = (cx.state(|| false), self.state.clone());
        // Never empty, or nothing would look now and then.
        zstack(els![color(Color::CLEAR).height(0.0), gave_way.get().then(|| small_words(Lines::words()).fill_width(H::Leading))]).task(move || { let state = state.clone(); async move {
            let mut lines = Lines::default();
            loop {
                let says = pplay_base::untracked(|| lines.look(&state.model.picture_state.peek(), state.model.picture_load().as_ref()));
                if gave_way.peek() != says { gave_way.set(says) }
                seconds(1.0).await;
            }
        } })
    }
}

/// Ways to see what the options do.
fn compare_lines(state: &Rc<PlayerState>) -> El {
    let (model, splits, shows) = (&state.model, state.clone(), state.clone());
    if model.picture_name().is_none() && !model.can_split() { return empty() }
    group(els![
        model.can_split().then(|| act_line(tr!("Compare side by side"), Icon::Picture, if model.split.with(Option::is_none) { String::new() } else { tr!("On") }, move || {
            splits.model.set_split(if splits.model.split.peek().is_none() { Some(0.5) } else { None });
            splits.close_panel();
        })),
        act_line(tr!("Show the original for 3 seconds"), Icon::Eye, "", move || { shows.close_panel(); shows.model.show_original_briefly() }),
    ])
}

/// A line to choose, with what it is for below its name.
#[track_caller]
pub fn about_line(words: String, about: String, is_on: bool, act: impl Fn() + 'static) -> El {
    let act: Act = Rc::new(act);
    part(move |cx| {
        let (theme, act) = (cx.theme(), act.clone());
        hstack(10.0, els![
            vstack(1.0, els![
                text(words.clone()).lettering(16.0, if is_on { Bold } else { Medium }).fg(if is_on { theme.ink } else { theme.text }),
                (!about.is_empty()).then(|| text(about.clone()).lettering(13.0, Regular).fg(theme.muted)),
            ]).align(H::Leading).text_align(H::Leading).fill_width(H::Leading),
            is_on.then(|| icon(Icon::Check, 21.0).fg(theme.ink)),
        ]).pad_y(4.0).min_height(48.0).content_shape(Shape::RECT).press_button(move || act())
            .says(Says { role: Some(Role::Button), is_selected: is_on.then_some(true), is_whole: true, ..Says::default() })
    })
}

/// A line of a panel that opens a list to choose from.
#[track_caller]
pub fn pick_menu<T: Clone + PartialEq + 'static>(words: impl Into<Rc<str>>, show: Option<Icon>, all: Vec<T>, value: T, name: impl Fn(&T) -> String + 'static, set: impl Fn(T) + 'static) -> El {
    let (words, now, name, set): (Rc<str>, Rc<str>, _, _) = (words.into(), name(&value).into(), Rc::new(name), Rc::new(set));
    menu(move || { let set = set.clone(); choices(&all, &value, |one| name(one), move |one| set(one)) }, move |cx, is_open| {
        let theme = cx.theme();
        let face = hstack(12.0, els![
            show.map(|show| icon(show, 22.0)),
            text(words.clone()).lettering(16.0, Medium).fill_width(H::Leading),
            text(now.clone()).lettering(15.0, Medium).fg(theme.muted).text_align(H::Trailing),
            icon(Icon::Updown, 16.0).fg(theme.muted),
        ]).fg(theme.text).min_height(44.0);
        PlainPress::PRESS.face(cx, face, is_open).says(Says { label: Some(words.clone()), value: Some(now.clone()), role: Some(Role::Button), is_whole: true, ..Says::default() })
    })
}

/// The single steps behind the presets, for who knows what they want.
pub struct StepsPanel { pub state: Rc<PlayerState>, pub layout: PlayerLayout }

impl View for StepsPanel {
    fn body(&self, _: &mut Cx) -> El {
        let changed = self.state.clone();
        PanelShell::new(tr!("Fine-tune the presets"), &self.state, self.layout).back(tr!("picture"), PlayerPanel::MorePicture).el(els![
            PictureStatus { state: self.state.clone() },
            PictureStepLines { changed: Rc::new(move || { changed.model.picture_settings_changed(); changed.settings_changed() }) },
        ])
    }
}

/// In the player and in Settings. They hold for every film.
pub struct PictureStepLines { pub changed: Act }

impl View for PictureStepLines {
    fn body(&self, cx: &mut Cx) -> El {
        let steps = cx.state(PictureSettings::steps);
        let eases_off = cx.state(PictureSettings::eases_off);
        let (now, changed) = (steps.get(), self.changed.clone());
        let set = Rc::new(move |change: &dyn Fn(&mut PictureSteps)| { steps.set(StepLines::change(|steps| change(steps))); changed() });
        let (lumas, chromas, bands, textures, sharpens, usual, eases) = (set.clone(), set.clone(), set.clone(), set.clone(), set.clone(), set, self.changed.clone());
        vstack(0.0, els![
            pick_menu(tr!("Enlarging"), None, StepLines::lumas(), now.luma, |luma| StepLines::luma_name(*luma), move |luma| lumas(&|steps| steps.luma = luma)),
            now.luma.map(|luma| small_words(luma.about()).pad_bottom(4.0)),
            pick_menu(tr!("Colour detail"), None, StepLines::chromas(), now.chroma, |chroma| StepLines::chroma_name(*chroma), move |chroma| chromas(&|steps| steps.chroma = chroma)),
            pick_menu(tr!("Colour bands"), None, StepLines::BANDS.to_vec(), now.bands, |count| StepLines::bands_name(*count), move |count| bands(&|steps| steps.bands = count)),
            pick_menu(tr!("Films larger than the screen"), None, StepLines::TEXTURES.to_vec(), now.keeps_texture, |keeps| StepLines::texture_name(*keeps), move |keeps| textures(&|steps| steps.keeps_texture = keeps)),
            panel_switch(tr!("Sharpen"), None, "", now.sharpens, move |on| sharpens(&|steps| steps.sharpens = on)),
            panel_switch(tr!("Ease off when it’s too much work"), None, "", eases_off.get(), move |on| { PictureSettings::set_eases_off(on); eases_off.set(on); eases() }),
            small_words(tr!("PPlay then changes to lighter shaders while the film plays, and back when there is time again. Off, all of them stay on even if the film stutters, and only heat takes some away.")).pad_bottom(4.0),
            (!now.are_automatic()).then(|| quiet(tr!("All by the preset"), 44.0, 20.0, move || usual(&|steps| *steps = PictureSteps::default())).pad_top(8.0)),
        ]).align(H::Leading)
    }
}

/// The colours, over the film.
pub struct ColoursBar { pub state: Rc<PlayerState>, pub layout: PlayerLayout }

impl View for ColoursBar {
    fn body(&self, _: &mut Cx) -> El {
        let (state, layout) = (&self.state, self.layout);
        let look = state.model.choices.with(|choices| choices.picture.clone());
        let resets = state.clone();
        let sliders = pplay_logic::player::look::PictureColours::sliders().into_iter().enumerate().map(|(at, slider)| {
            let (state, value) = (state.clone(), (slider.get)(&look.colours));
            amount_line(slider.name.clone(), value, pplay_logic::player::look::PictureColours::RANGE, move |value| {
                if let Some(look) = Colours::changed(&state.model.choices.peek().picture, &slider, value) { state.model.set_picture(look); state.touch() }
            }).id(at)
        }).collect();
        PanelBar::new(tr!("Colours"), state, layout).low().el(els![
            hstack(10.0, els![
                text(tr!("Colours")).lettering(18.0, Bold).line_limit(1).says(Says { role: Some(Role::Heading), ..Says::default() }),
                spacer(0.0),
                (!look.colours.are_plain()).then(|| group(els![
                    CompareButton { state: state.clone() },
                    quiet(tr!("Reset"), 40.0, 14.0, move || { resets.model.change_picture(|look| look.colours = Default::default()); resets.touch() }),
                ])),
                bar_close(state),
            ]),
            lazy_vgrid(Columns::Count(Colours::columns(&layout)), 24.0, 0.0, sliders),
        ])
    }
}

/// How far an ordinary film goes in HDR, over the film.
pub struct GlowBar { pub state: Rc<PlayerState>, pub layout: PlayerLayout }

impl View for GlowBar {
    fn body(&self, cx: &mut Cx) -> El {
        let (state, layout, _) = (&self.state, self.layout, self.state.setting_changes.get());
        // What the button "for every film" did.
        let answer = cx.state(|| None::<String>);
        let (glow, lift) = (state.model.glow(), state.model.lift());
        let set = { let state = state.clone(); Rc::new(move |glow: HDRGlow| { state.model.change_picture(|look| look.glow = Glow::kept(glow)); answer.set(None); state.touch() }) };
        let sliders = Glow::sliders(lift);
        let columns = Glow::columns(&layout, sliders.len());
        let lines = sliders.into_iter().enumerate().map(|(at, slider)| {
            let (set, value) = (set.clone(), (slider.get)(&glow));
            amount_line(slider.name.clone(), value, HDRGlow::RANGE, move |value| { let mut next = glow; (slider.set)(&mut next, value); if next != glow { set(next) } }).id(at)
        }).collect();
        let (resets, all) = (set, state.clone());
        PanelBar::new(tr!("HDR brightness"), state, layout).low().el(els![
            hstack(10.0, els![
                text(tr!("HDR brightness")).lettering(18.0, Bold).line_limit(1).says(Says { role: Some(Role::Heading), ..Says::default() }),
                spacer(0.0),
                (!glow.is_plain()).then(|| quiet(tr!("Reset"), 40.0, 14.0, move || resets(HDRGlow::default()))),
                Glow::kept(glow).map(|_| quiet(tr!("For every film"), 40.0, 14.0, move || { answer.set(Some(all.model.use_glow_for_all())); all.settings_changed() })),
                bar_close(state),
            ]),
            answer.get().map(done_line),
            lazy_vgrid(Columns::Count(columns), 24.0, 0.0, lines),
        ])
    }
}

/// A slider with its name and its value, and 0 in the middle.
#[track_caller]
fn amount_line(name: String, value: i64, range: std::ops::RangeInclusive<i64>, set: impl Fn(i64) + 'static) -> El {
    let set = Rc::new(set);
    part(move |cx| {
        let (theme, set, ends) = (cx.theme(), set.clone(), (*range.start() as f64, *range.end() as f64));
        hstack(10.0, els![
            text(name.clone()).lettering(15.0, Medium).line_limit(1).width_at(84.0, H::Leading),
            slider(Amount::place(value, &range), ends, theme.accent, name.clone(), move |place| set(Amount::value(place))),
            text(Amount::words(value)).lettering(15.0, SemiBold).monospaced_digit().width_at(40.0, H::Trailing),
        ]).min_height(40.0)
    })
}

/// Shows the film with each size of Anime4K for a few seconds, and says which is the most this device keeps up with.
pub struct TrialBar { pub state: Rc<PlayerState>, pub layout: PlayerLayout }

impl View for TrialBar {
    fn body(&self, cx: &mut Cx) -> El {
        let (theme, state, run) = (cx.theme(), self.state.clone(), cx.keep(ShaderTrialRun::default));
        let now = run.state.get();
        let testing = if let TrialState::Testing { part, .. } = &now { Some(*part) } else { None };
        let (stops, tries) = (state.clone(), state.clone());
        PanelBar::new(tr!("Anime4K test"), &self.state, self.layout).el(els![
            hstack(12.0, els![
                vstack(2.0, els![
                    text(TrialWords::head(&now)).lettering(18.0, Bold).says(Says { role: Some(Role::Heading), ..Says::default() }),
                    text(TrialWords::words(&now)).lettering(15.0, Regular).fg(theme.muted),
                ]).align(H::Leading).fixed(false, true),
                spacer(0.0),
                if testing.is_some() { quiet(tr!("Stop"), 44.0, 18.0, move || stops.open_panel(PlayerPanel::Shaders)) } else { bar_close(&state) },
            ]),
            testing.map(|part| { let (part, accent) = (part, theme.accent); geometry(move |geo, _| filled_part(part, geo.size.w, accent).height(4.0)).height(4.0)
                .pad_trailing(4.0).pad_bottom(4.0).accessibility_label(tr!("Anime4K test")) }),
        ]).task(move || {
            let (run, state) = (run.clone(), tries.clone());
            async move {
                let is_soft = state.model.choices.peek_with(|choices| TrialWords::is_soft(&choices.picture));
                run.run(&*state.model, is_soft, Duration::from_secs(1)).await;
                announce(&TrialWords::words(&run.state.peek()));
            }
        })
    }
}
