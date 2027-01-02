//! The shaders in use and all others to pick from. The same in the player, for one film, and in Settings, for all of them.

use pplay_logic::player::controls::{PlayerLayout, PlayerPanel, ShaderLibrary as Library, ShaderRow, ShadersPanel as Words};
use pplay_logic::player::look::{Shaders, Weight};
use pplay_window::FileWish;

use crate::player::{InPanel, PanelShell, PictureStatus, PlayerState, done_line, every_second, panel_back, panel_switch, quiet, small_words};
use crate::prelude::*;

pub struct ShaderLibrary {
    pub picked: Bind<Vec<String>>,
    /// For the film that plays, or `None` in Settings.
    pub is_hdr: Option<bool>,
    /// The viewer writes, so keys are letters and not the player's.
    pub is_writing: State<bool>,
    /// Tries the sizes of Anime4K with the film that plays.
    pub tests: Option<Act>,
}

/// What is being asked at the moment.
#[derive(Clone, Copy)]
struct Asks { link: State<bool>, name: State<bool>, text: State<String>, renames: State<Option<String>>, deletes: State<Option<String>> }

fn is_some(one: State<Option<String>>) -> Bind<bool> {
    Bind::new(move || one.with(Option::is_some), move |on| if !on { one.set(None) })
}

fn shader_part(theme: &Theme, name: String, content: Vec<El>) -> El {
    let mut all = vec![text(name).lettering(14.0, Bold).fg(theme.muted).pad_bottom(2.0).says(Says { role: Some(Role::Heading), ..Says::default() })];
    all.extend(content);
    vstack(0.0, all).align(H::Leading)
}

#[track_caller]
fn row(one: ShaderRow, act: impl Fn() + 'static) -> El {
    let act: Act = Rc::new(act);
    part(move |cx| {
        let (theme, act, is_on) = (cx.theme(), act.clone(), one.is_on);
        hstack(10.0, els![
            vstack(1.0, els![
                text(one.name.clone()).lettering(16.0, if is_on { Bold } else { Medium }).fg(if is_on { theme.ink } else { theme.text }),
                (!one.about.is_empty()).then(|| text(one.about.clone()).lettering(13.0, Regular).fg(theme.muted).line_limit(2)),
            ]).align(H::Leading).text_align(H::Leading).fill_width(H::Leading),
            one.weight.map(|weight| {
                let is_heavy = weight == Weight::Heavy;
                text(weight.words()).lettering(13.0, if is_heavy { Bold } else { Medium }).fg(if is_heavy { theme.text } else { theme.muted })
            }),
            is_on.then(|| icon(Icon::Check, 21.0).fg(theme.ink)),
        ]).pad_y(5.0).min_height(44.0).content_shape(Shape::RECT).press_button(move || act())
            .says(Says { role: Some(Role::Button), is_selected: is_on.then_some(true), is_whole: true, ..Says::default() })
    })
}

impl ShaderLibrary {
    fn in_use(&self, theme: &Theme, library: &Rc<Library>, asks: &Asks) -> Option<El> {
        let picked = self.picked.get();
        if picked.is_empty() || library.is_searching() || self.is_writing.get() { return None }
        let (count, files, moves) = (picked.len(), picked.clone(), library.clone());
        let lines = picked.iter().enumerate().map(|(place, file)| {
            let (out, gone, name) = (library.clone(), file.clone(), Shaders::name(file));
            let problem = library.problems.with(|problems| problems.get(file).map(|problem| problem.words.clone()));
            (file.clone(), hstack(10.0, els![
                text((place + 1).to_string()).lettering(15.0, Bold).monospaced_digit().fg(theme.muted).min_width(18.0),
                vstack(1.0, els![text(name.clone()).lettering(16.0, Medium).line_limit(1), problem.map(|words| text(words).lettering(13.0, Regular).fg(theme.muted).line_limit(1))]).align(H::Leading).fill_width(H::Leading),
                (count > 1).then(|| icon(Icon::Grip, 20.0).fg(theme.muted)),
                icon_button(tr!("Take out %@", name), Icon::Close, 18.0, move || out.take_out(&gone)).fg(theme.muted),
            ]).height(44.0))
        }).collect();
        let (name, out) = (asks.clone(), library.clone());
        Some(shader_part(theme, tr!("In use"), els![
            order_list(44.0, lines, move |from, to| moves.place(&files[from], to)),
            (count > 1).then(|| small_words(tr!("They run in this order. Drag one to move it."))),
            hstack(8.0, els![
                library.can_save().then(|| quiet(tr!("Save as a set"), 40.0, 14.0, move || { name.text.set(String::new()); name.name.set(true) })),
                quiet(tr!("Take all out"), 40.0, 14.0, move || out.take_all_out()),
            ]).pad_top(6.0),
        ]))
    }

    fn adding(&self, theme: &Theme, library: &Rc<Library>, asks: &Asks) -> El {
        let (shape, back) = (Shape::rounded(theme.corner.min(22.0)), theme.surface);
        let (clears, is_writing, files, links) = (library.clone(), self.is_writing, library.clone(), asks.clone());
        let (is_loading, tone) = (library.is_loading.get(), theme.text);
        let face = shape.clone();
        hstack(8.0, els![
            hstack(8.0, els![
                icon(Icon::Search, 19.0).fg(theme.muted),
                text_field(library.search.bind(), tr!("Search")).prompt_color(theme.muted.into()).tint(theme.accent.into()).el().lettering(16.0, Regular).fg(theme.text)
                    .focused(self.is_writing.bind()).accessibility_label(tr!("Search shaders")).fill_width(H::Leading),
                library.is_searching().then(|| icon_button(tr!("Clear"), Icon::Close, 16.0, move || clears.search.set(String::new())).fg(theme.muted)),
            ]).pad_leading(12.0).min_height(44.0).back(back, shape).on_tap(move || is_writing.set(true)),
            menu(move || {
                let (files, links) = (files.clone(), links.clone());
                vec![
                    MenuItem::new(tr!("From Files"), move || {
                        let Some(window) = MainWindow::shared().window() else { return };
                        let wish = FileWish { title: tr!("Add a shader"), many: true, kinds: vec![(tr!("Shaders"), vec!["glsl".into(), "hook".into()])], ..FileWish::default() };
                        let (asked, files) = (pplay_window::ask_for_files(&window, wish), files.clone());
                        spawn(async move { files.add(asked.await) });
                    }),
                    MenuItem::new(tr!("From a link"), move || { links.text.set(String::new()); links.link.set(true) }),
                ]
            }, move |cx, is_open| {
                let face = hstack(7.0, els![if is_loading { spinner(16.0, tone) } else { icon(Icon::Plus, 18.0) }, text(tr!("Add")).lettering(15.0, Bold)]).fg(tone).pad_x(14.0).min_height(44.0).back(back, face.clone());
                PlainPress::PRESS.face(cx, face, is_open).says(Says { label: Some(tr!("Add a shader").into()), role: Some(Role::Button), is_whole: true, ..Says::default() })
            }),
        ])
    }

    fn ready(&self, theme: &Theme, library: &Rc<Library>) -> Vec<El> {
        let uses = |one: ShaderRow| { let (library, files) = (library.clone(), one.files.clone()); row(one, move || library.use_files(&files)) };
        let sets = library.sets.get();
        let own = library.own_sets().into_iter().zip(sets).map(|(one, set)| {
            let (library, id) = (library.clone(), set.id.clone());
            uses(one).context_menu(move || { let (library, id) = (library.clone(), id.clone()); vec![MenuItem::new(tr!("Delete"), move || library.delete_set(&id)).destructive()] }).id(set.id)
        }).collect::<Vec<El>>();
        let sizes = library.sizes().into_iter().enumerate().map(|(size, (name, is_on))| { let library = library.clone(); chip(name, is_on, move || library.use_size(size)).id(size) }).collect();
        let softer = library.clone();
        let mut ready: Vec<El> = library.ready().into_iter().map(|one| { let name = one.name.clone(); uses(one).id(name) }).collect();
        ready.push(vstack(8.0, els![
            vstack(1.0, els![text("Anime4K").lettering(16.0, Medium), small_words(tr!("Bold, restored lines for anime. Each size has more detail and more work."))]).align(H::Leading),
            hstack(6.0, sizes),
            panel_switch(tr!("Softer lines"), None, "", library.is_soft.get(), move |on| softer.set_soft(on)),
            Library::last_test().map(small_words),
            match self.tests.clone() {
                Some(tests) => quiet(tr!("Find the best size for this device"), 44.0, 16.0, move || tests()),
                None => small_words(tr!("In the player you can test which size this device keeps up with: Picture, then My shaders.")),
            },
        ]).align(H::Leading).pad_top(8.0));
        els![(!own.is_empty()).then(|| shader_part(theme, tr!("Your sets"), own)), shader_part(theme, tr!("Ready to use"), ready)]
    }

    fn line(&self, library: &Rc<Library>, asks: &Asks, file: String) -> El {
        let (toggles, picked, asks, key) = (library.clone(), file.clone(), asks.clone(), file.clone());
        row(library.line(&file), move || toggles.toggle(&picked)).context_menu(move || {
            let (renames, deletes, shows) = ((asks.clone(), file.clone()), (asks.clone(), file.clone()), file.clone());
            let mut items = Vec::new();
            if Shaders::is_own(&file) {
                items.push(MenuItem::new(tr!("Rename"), move || {
                    let (asks, file) = &renames;
                    asks.text.set(file.rsplit_once('.').map_or(file.as_str(), |(name, _)| name).to_owned());
                    asks.renames.set(Some(file.clone()));
                }));
                items.push(MenuItem::new(tr!("Delete"), move || deletes.0.deletes.set(Some(deletes.1.clone()))).destructive());
            }
            items.push(MenuItem::new(tr!("Show in Explorer"), move || pplay_window::show_file(&Shaders::folder().join(&shows))));
            items
        }).id(key)
    }
}

impl View for ShaderLibrary {
    fn body(&self, cx: &mut Cx) -> El {
        let (theme, asks, writes) = (cx.theme(), Asks { link: cx.state(|| false), name: cx.state(|| false), text: cx.state(String::new), renames: cx.state(|| None), deletes: cx.state(|| None) }, self.is_writing);
        let library = (*cx.keep(|| Library::new(self.picked.clone(), self.is_hdr))).clone();
        let mut parts = els![self.in_use(&theme, &library, &asks), self.adding(&theme, &library, &asks)];
        if !library.is_searching() {
            parts.extend(self.ready(&theme, &library));
            let effects = library.for_hdr().into_iter().map(|one| { let (library, name) = (library.clone(), one.name.clone()); row(one, move || library.use_effect(&name)) }).collect::<Vec<El>>();
            if !effects.is_empty() { parts.push(shader_part(&theme, tr!("Only for HDR"), effects)) }
        }
        parts.extend(library.groups().into_iter().map(|(group, files)| {
            shader_part(&theme, group.name(), files.into_iter().map(|file| self.line(&library, &asks, file)).collect()).id(group.name())
        }));
        if library.finds_nothing() { parts.push(text(tr!("No shader has that in its name.")).lettering(15.0, Regular).fg(theme.muted)) }
        let (fetches, saves, renames, deletes, notes) = (library.clone(), library.clone(), library.clone(), library.clone(), library.note.state());
        let (linked, named, renamed, deleted) = (asks.clone(), asks.clone(), asks.clone(), asks.clone());
        vstack(18.0, parts).align(H::Leading).on_disappear(move || writes.set(false))
            .dialog(asks.link.bind(), move || {
                let (text, library) = (linked.text.clone(), fetches.clone());
                Dialog::new(tr!("Shader from a link")).message(tr!("A link to a .glsl or .hook file. Its page on GitHub works too.")).field(text.bind(), "https://github.com/…")
                    .button(tr!("Add"), ButtonRole::Usual, move || library.fetch(text.peek())).button(tr!("Cancel"), ButtonRole::Cancel, || {})
            })
            .dialog(asks.name.bind(), move || {
                let (text, library) = (named.text.clone(), saves.clone());
                Dialog::new(tr!("Save as a set")).field(text.bind(), tr!("Name")).button(tr!("Save"), ButtonRole::Usual, move || library.save(&text.peek())).button(tr!("Cancel"), ButtonRole::Cancel, || {})
            })
            .dialog(is_some(asks.renames), move || {
                let (text, library, file) = (renamed.text.clone(), renames.clone(), renamed.renames.peek().unwrap_or_default());
                Dialog::new(tr!("Another name")).field(text.bind(), tr!("Name")).button(tr!("Rename"), ButtonRole::Usual, move || library.rename(file.clone(), text.peek())).button(tr!("Cancel"), ButtonRole::Cancel, || {})
            })
            .dialog(is_some(asks.deletes), move || {
                let (library, file) = (deletes.clone(), deleted.deletes.peek().unwrap_or_default());
                Dialog::new(tr!("Delete %@?", Shaders::name(&file))).message(tr!("It is also taken out of your sets.")).button(tr!("Delete"), ButtonRole::Destructive, move || library.delete(&file))
                    .button(tr!("Cancel"), ButtonRole::Cancel, || {})
            })
            .dialog(is_some(library.note.state()), move || Dialog::new(notes.peek().unwrap_or_default()).button(tr!("OK"), ButtonRole::Cancel, || {}))
    }
}

/// The shaders for this film or series.
pub struct ShadersPanel { pub state: Rc<PlayerState>, pub layout: PlayerLayout, pub note: Option<String> }

impl View for ShadersPanel {
    fn body(&self, cx: &mut Cx) -> El {
        // What the button "for every film" did.
        let (state, answer, _) = (&self.state, cx.state(|| None::<String>), self.state.setting_changes.get());
        let look = state.model.choices.with(|choices| choices.picture.clone());
        let (heads, gets, sets, tests, for_all) = (state.clone(), state.clone(), state.clone(), state.clone(), Words::can_be_for_all(&look));
        let picked = Bind::new(move || gets.model.choices.with(|choices| choices.picture.own_shaders().unwrap_or_default()), move |files| {
            let look = sets.model.choices.peek_with(|choices| Words::pick(&choices.picture, files));
            sets.model.set_picture(look);
            answer.set(None);
            sets.touch();
        });
        PanelShell::new(tr!("My shaders"), state, self.layout).note(self.note.clone()).whole(true).own_head(0.0).el(els![
            // Nothing says when the shaders begin to draw, which is when they can be compared.
            every_second(move |_| {
                let state = &heads;
                let back = state.clone();
                let head = panel_back(tr!("My shaders"), &tr!("picture"), move || back.open_panel(PlayerPanel::MorePicture)).fixed_size();
                let (splits, all) = (state.clone(), state.clone());
                let buttons = group(els![
                    state.model.can_split().then(|| quiet(tr!("Compare"), 40.0, 14.0, move || { splits.model.set_split(Some(0.5)); splits.close_panel() }).fixed_size()),
                    for_all.then(|| quiet(tr!("Use for every film"), 40.0, 14.0, move || { answer.set(all.model.use_picture_for_all()); all.settings_changed() }).fixed_size()),
                ]);
                // Both buttons don't fit beside the name in a narrow window.
                fits(Some(Axis::Across), els![
                    hstack(8.0, els![head.clone(), spacer(0.0), buttons.clone()]),
                    vstack(6.0, els![head, hstack(8.0, els![buttons])]).align(H::Leading),
                ])
            }).beside_close().as_panel_top(),
            answer.get().map(done_line),
            look.own_shaders().is_some().then(|| PictureStatus { state: state.clone() }),
            scroll(Axis::Down, ShaderLibrary {
                picked, is_hdr: Some(state.model.is_hdr()), is_writing: state.is_writing.state(), tests: Some(Rc::new(move || tests.open_panel(PlayerPanel::Trial))),
            }.el().pad_y(4.0).beside_scroll_bar()).el().bar_at_the_edge(),
        ])
    }
}
