//! The font of subtitles, their colours and their edge. The same in the player and in Settings.

use pplay_base::blocking;
use pplay_draw::text::{Face, Font};
use pplay_logic::player::SubtitleKind;
use pplay_logic::player::controls::{PlayerLayout, PlayerPanel};
use pplay_logic::player::look::{AnimeLines, AnimeLinesSlider, LetterLines, OwnFonts, PictureSettings, StyledSubtitles, SubtitleLook, colour};
use pplay_window::FileWish;

use crate::player::{PanelShell, PlayerState, behind_samples, panel_parts, panel_switch, quiet, slider, subtitle_sample};
use crate::prelude::*;

/// Hears of each change.
pub type SetsLook = Rc<dyn Fn(SubtitleLook)>;

fn changed(look: &SubtitleLook, change: impl FnOnce(&mut SubtitleLook)) -> SubtitleLook { let mut next = look.clone(); change(&mut next); next }

pub fn letter_colours(look: &SubtitleLook, set: &SetsLook) -> El {
    vstack(14.0, LetterLines::colours(look).into_iter().enumerate().map(|(place, line)| {
        let (look, set, sets) = (look.clone(), set.clone(), line.set);
        swatches(line.name, line.colours, line.colour, Rc::new(move |colour| set(changed(&look, |look| look.set(|own| sets(own, colour)))))).id(place)
    }).collect()).align(H::Leading)
}

/// Everything about the letters that goes from less to more, or is on or off.
pub fn letter_steps(look: &SubtitleLook, set: &SetsLook) -> El {
    let switches = LetterLines::switches(look).into_iter().enumerate().map(|(place, line)| {
        let (look, set, sets) = (look.clone(), set.clone(), line.set);
        panel_switch(line.name, None, "", line.is_on, move |is_on| set(changed(&look, |look| look.set(|own| sets(own, is_on))))).id(place)
    }).collect::<Vec<El>>();
    let steps = LetterLines::steps(look).into_iter().map(|step| {
        let (look, set, name) = (look.clone(), set.clone(), step.name.clone());
        letter_slider(name.clone(), step.value, (*step.range.start(), *step.range.end()), step.words.clone(), move |wanted| {
            let mut next = look.clone();
            if step.set(&mut next, wanted) { set(next) }
        }).id(name)
    }).collect::<Vec<El>>();
    let back = LetterLines::back(look).map(|words| { let (look, set) = (look.clone(), set.clone()); quiet(words, 44.0, 16.0, move || set(changed(&look, |look| look.own = None))).pad_top(8.0) });
    vstack(0.0, els![switches, steps, back]).align(H::Leading)
}

/// A slider below its name and its value.
#[track_caller]
pub fn letter_slider(name: String, value: f64, range: (f64, f64), words: String, set: impl Fn(f64) + 'static) -> El {
    let set = Rc::new(set);
    part(move |cx| {
        let set = set.clone();
        vstack(0.0, els![
            hstack(12.0, els![text(name.clone()).lettering(16.0, Medium).fill_width(H::Leading), text(words.clone()).lettering(15.0, SemiBold).monospaced_digit()]).accessibility_hidden(true),
            slider(value.clamp(range.0, range.1), range, cx.theme().accent, name.clone(), move |place| set(place)).min_height(40.0)
                .says(Says { label: Some(name.clone().into()), value: Some(words.clone().into()), ..Says::default() }),
        ]).align(H::Leading).pad_top(6.0)
    })
}

/// How bold PPlay's network for anime makes lines, for all that it enlarges.
#[track_caller]
pub fn anime_lines_slider(tell: impl Fn() + 'static) -> El {
    let tell = Rc::new(tell);
    part(move |cx| {
        let (now, kept) = (cx.state(PictureSettings::anime_lines), cx.keep(|| { let tell = tell.clone(); AnimeLinesSlider::new(move || tell()) }));
        let (range, lines): (_, AnimeLines) = (AnimeLinesSlider::range(), now.get());
        letter_slider(tr!("Lines"), lines.raw() as f64, (*range.start(), *range.end()), lines.name(), move |place| { kept.set(place); now.set(kept.lines()) })
    })
}

/// A few colours beside each other, and any other at the end.
#[track_caller]
fn swatches(name: String, colours: Vec<(String, &'static str)>, now: String, set: Rc<dyn Fn(String)>) -> El {
    part(move |_| {
        let (others, start, other) = (set.clone(), now.clone(), tr!("%@, another", name.clone()));
        let is_other = !colours.iter().any(|(_, hex)| *hex == now);
        vstack(4.0, els![
            text(name.clone()).lettering(16.0, Medium).accessibility_hidden(true),
            hstack(4.0, els![
                colours.iter().map(|(word, hex)| { let (set, hex) = (set.clone(), *hex); dot(format!("{name}, {word}"), colour(hex).into(), now == hex, move || set(hex.to_owned())).id(hex) }).collect::<Vec<El>>(),
                dot(other, every_colour(), is_other, move || {
                    let Some(window) = MainWindow::shared().window() else { return };
                    let (asked, set) = (pplay_window::ask_for_colour(&window, &start), others.clone());
                    spawn(async move { if let Some(colour) = asked.await { set(colour) } });
                }),
            ]),
        ]).align(H::Leading)
    })
}

/// What the dot for any other colour is filled with.
fn every_colour() -> Fill {
    let colours = ["FF3B30", "FFCC00", "34C759", "0A84FF", "BF5AF2"].map(colour);
    linear(&colours.map(Color::from), Unit::LEADING, Unit::TRAILING)
}

fn dot(words: String, fill: Fill, is_on: bool, act: impl Fn() + 'static) -> El {
    let act: Act = Rc::new(act);
    part(move |cx| {
        let (theme, act) = (cx.theme(), act.clone());
        Shape::Circle.fill(fill.clone()).overlay(Shape::Circle.border(theme.line, 1.0)).frame(30.0, 30.0).padding(4.0).when(is_on, |dot| dot.overlay(Shape::Circle.border(theme.accent, 3.0)))
            .frame(44.0, 44.0).content_shape(Shape::RECT).press_button(move || act())
            .says(Says { label: Some(words.clone().into()), role: Some(Role::Button), is_selected: is_on.then_some(true), is_whole: true, ..Says::default() })
    })
}

/// Every font as it looks, with the viewer's own and the way to add one.
/// - `font`: `None` for the usual one.
pub struct FontTiles { pub font: Option<String>, pub set: Rc<dyn Fn(Option<String>)> }

impl FontTiles {
    fn face(theme: &Theme, name: String, is_on: bool, inside: El) -> El {
        let shape = Shape::rounded(theme.small_corner);
        vstack(4.0, els![
            inside.frame(96.0, 50.0).back(behind_samples(), shape.clone()).when(is_on, |tile| tile.overlay(shape.border(theme.accent, 3.0))),
            text(name).lettering(13.0, if is_on { Bold } else { Medium }).line_limit(1).minimum_scale_factor(0.8).fg(if is_on { theme.text } else { theme.muted }).max_width(96.0),
        ])
    }

    fn tile(&self, theme: &Theme, family: Option<String>) -> El {
        let (is_on, set, name) = (self.font == family, self.set.clone(), family.clone());
        let look = SubtitleLook { font: family.clone(), ..SubtitleLook::default() };
        let font = Font { face: Face::Family { name: look.family().into(), weight: 600 }, size: 22.0, tracking: 0.0, even_digits: false, italic: false };
        FontTiles::face(theme, family.clone().unwrap_or_else(|| tr!("Usual")), is_on, text("Abc").font(font).fg(Tone::WHITE)).press_button(move || set(name.clone()))
            .says(Says { label: Some(family.clone().unwrap_or_else(|| tr!("Usual font")).into()), role: Some(Role::Button), is_selected: is_on.then_some(true), is_whole: true, ..Says::default() })
            .id(family)
    }
}

impl View for FontTiles {
    fn body(&self, cx: &mut Cx) -> El {
        let (theme, own, deletes, note) = (cx.theme(), cx.state(Vec::<String>::new), cx.state(|| None::<String>), cx.state(|| None::<String>));
        let looks = move || async move { own.set(blocking(OwnFonts::families).await) };
        let (adds, plus) = (self.set.clone(), theme.clone());
        let add = part(move |_| {
            let adds = adds.clone();
            FontTiles::face(&plus, tr!("Add a font"), false, icon(Icon::Plus, 24.0).fg(Tone::WHITE)).press_button(move || {
                let Some(window) = MainWindow::shared().window() else { return };
                let wish = FileWish { title: tr!("Add a font"), many: true, kinds: vec![(tr!("Fonts"), OwnFonts::ENDINGS.map(str::to_owned).to_vec())], ..FileWish::default() };
                let (asked, adds) = (pplay_window::ask_for_files(&window, wish), adds.clone());
                spawn(async move {
                    let files = asked.await;
                    if files.is_empty() { return }
                    let added = blocking(move || files.iter().map(|file| OwnFonts::add(file).map_err(|problem| problem.to_string())).collect::<Result<Vec<String>, String>>()).await;
                    looks().await;
                    match added {
                        Ok(families) => if let Some(family) = families.last() { adds(Some(family.clone())) },
                        Err(words) => note.set(Some(words)),
                    }
                });
            }).accessibility_hint(tr!("A file that ends in .ttf, .otf or .ttc"))
        });
        let mut tiles = vec![self.tile(&theme, None)];
        tiles.extend(own.get().into_iter().map(|family| {
            let gone = family.clone();
            self.tile(&theme, Some(family)).context_menu(move || { let gone = gone.clone(); vec![MenuItem::new(tr!("Delete"), move || deletes.set(Some(gone.clone()))).destructive()] })
        }));
        tiles.extend(SubtitleLook::FONTS.iter().map(|family| self.tile(&theme, Some((*family).to_owned()))));
        tiles.push(add);
        let (now, set) = (self.font.clone(), self.set.clone());
        scroll(Axis::Across, hstack(8.0, tiles).align(V::Top)).no_bar().el().task(looks)
            .dialog(Bind::new(move || deletes.with(Option::is_some), move |on| if !on { deletes.set(None) }), move || {
                let (family, now, set) = (deletes.peek().unwrap_or_default(), now.clone(), set.clone());
                Dialog::new(tr!("Delete %@?", family.clone())).button(tr!("Delete"), ButtonRole::Destructive, move || {
                    let (gone, was_on, set) = (family.clone(), now.as_ref() == Some(&family), set.clone());
                    spawn(async move {
                        blocking(move || OwnFonts::delete(&gone)).await;
                        looks().await;
                        if was_on { set(None) }
                    });
                }).button(tr!("Cancel"), ButtonRole::Cancel, || {})
            })
            .dialog(Bind::new(move || note.with(Option::is_some), move |on| if !on { note.set(None) }), move || Dialog::new(note.peek().unwrap_or_default()).button(tr!("OK"), ButtonRole::Cancel, || {}))
    }
}

/// Over the film, which shows each change at once.
pub struct LettersPanel { pub state: Rc<PlayerState>, pub layout: PlayerLayout }

/// Nothing here would change the film's own subtitles otherwise, and that would look like a fault.
fn note(theme: &Theme, words: String, is_styled: bool, change: impl Fn() + 'static) -> El {
    hstack(12.0, els![
        text(words).lettering(15.0, Regular).fg(theme.muted).fixed(false, true),
        spacer(0.0),
        is_styled.then(|| quiet(tr!("Use my style"), 44.0, 14.0, change)),
    ])
}

impl View for LettersPanel {
    fn body(&self, cx: &mut Cx) -> El {
        let (theme, state, model, _) = (cx.theme(), self.state.clone(), &self.state.model, self.state.setting_changes.get());
        let look = model.choices.with(|choices| choices.subtitle_look.clone());
        let kind = model.subtitles.with(|all| all.iter().find(|track| track.selected).map_or(SubtitleKind::Plain, |track| track.kind));
        let set: SetsLook = Rc::new(move |look| { state.model.set_subtitle_look(look); state.touch() });
        let (styles, fonts, styled, font, hides) = (set.clone(), set.clone(), look.clone(), look.clone(), self.state.clone());
        let has_subtitles = model.subtitles.with(|all| all.iter().any(|track| track.selected));
        PanelShell::new(tr!("Letters and colours"), &self.state, self.layout).note(Some(if model.has_anime_subtitles() { tr!("For all anime.") } else { tr!("For every film.") }))
            .back(tr!("audio and subtitles"), PlayerPanel::Tracks).el(els![
                kind.words(&look).map(|words| note(&theme, words, kind == SubtitleKind::Styled, move || styles(changed(&styled, |look| look.styled = Some(StyledSubtitles::Mine))))),
                FontTiles { font: look.font.clone(), set: Rc::new(move |family| fonts(changed(&font, |look| look.font = family))) },
                panel_parts(self.layout, 44.0, els![
                    subtitle_sample(tr!("That’s not an echo."), &look, 420.0, 1.0).flex(Flexible { min_h: Some(60.0), max_w: Some(f64::INFINITY), ..flexible() })
                        .back(behind_samples(), Shape::rounded(8.0)).pad_bottom(12.0).accessibility_hidden(true),
                    letter_colours(&look, &set),
                ], els![
                    letter_steps(&look, &set),
                    LetterLines::can_hide_sounds(kind, true, has_subtitles).then(|| panel_switch(
                        tr!("Hide sounds and names"), None, tr!("Leaves only what is said, where subtitles also describe sounds."), Settings::bool(LetterLines::HIDES_SOUNDS).unwrap_or(false), move |on| {
                            Settings::set(LetterLines::HIDES_SOUNDS, on);
                            // The film's lines are read again without them.
                            hides.model.set_subtitle_look(hides.model.choices.peek_with(|choices| choices.subtitle_look.clone()));
                            hides.settings_changed();
                        },
                    )),
                ]),
            ])
    }
}
