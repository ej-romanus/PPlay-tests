//! Themes, accent colours, poster sizes and hover previews.

use pplay_logic::home::HomeShelf;

use crate::prelude::*;

/// Themes, accent colours, poster sizes and hover previews.
pub struct AppearancePage { pub go_back: Option<Act> }

impl View for AppearancePage {
    fn body(&self, cx: &mut Cx) -> El {
        cx.keep(|| {
            // Fonts are loaded once at start-up via Lettering::load().
            Lettering::load();
        });
        let has_top_bar = cx.measures().has_top_bar();
        NamedPage { go_back: self.go_back.clone(), ..NamedPage::new(tr!("Appearance"), els![
            section(tr!("Theme"), theme_choice()),
            section(tr!("Accent colour"), accent_choice()),
            section(tr!("Posters"), poster_size_choice()),
            has_top_bar.then(|| section(tr!("With a pointer"), preview_switch())),
        ]) }.el()
    }
}

fn section(name: String, content: El) -> El {
    vstack(13.0, els![row_head(name).el(), content]).align(H::Leading)
}

fn preview_switch() -> El {
    let setting: KeptSetting<bool> = KeptSetting::new("HoverPreviews", true);
    card(els![switch_line(setting.bind(), line_words(tr!("Preview titles"), tr!("A larger card comes up when the pointer rests on a poster")))])
        .max_width_at(640.0, H::Leading)
}

// MARK: Themes

fn theme_choice() -> El {
    part(|cx| {
        let measures = cx.measures();
        let ring = 11.0;
        let room = 720.0_f64.min(measures.page()) - 2.0 * (measures.margin() - 5.0);
        let width = ((room - 4.0 * 8.0) / 5.0 - ring).floor().clamp(80.0, 158.0);
        let card_size = size(width, width * 1.5);
        let items: Vec<El> = ThemeName::ALL.iter().enumerate().flat_map(|(at, &name)| {
            let gap = (at > 0).then(|| spacer(0.0));
            let one = theme_preview(name, card_size);
            gap.into_iter().chain(std::iter::once(one))
        }).collect();
        hstack(0.0, items).align(V::Top).pad_x(measures.margin() - 5.0)
    })
}

fn theme_preview(name: ThemeName, card_size: Size) -> El {
    part(move |cx| {
        let (look, theme) = (Look::shared(), cx.theme());
        let is_chosen = look.name() == name;
        let featured = HomeShelf::shared().featured();
        let poster = featured.as_ref().and_then(|one| one.title.poster.as_ref());
        let preview_theme = Theme::new(name, Pictures::shared().known_tint(poster), look.accent());
        let title = preview_theme.title;
        let shape = Shape::rounded(17.0);
        let ring_color = if is_chosen { theme.ink } else { theme.ink.opacity(0.0) };
        let face = vstack(7.0, els![
            small_home(preview_theme, card_size).padding(5.5).overlay(shape.border(ring_color, 2.5)),
            text(title).lettering(if card_size.w > 120.0 { 15.0 } else { 14.0 }, SemiBold).fg(theme.text).line_limit(2).text_align(H::Center)
                .max_width(card_size.w + 11.0),
        ]);
        face.press_button(move || Look::shared().set_name(name))
            .says(Says { label: Some(title.into()), role: Some(Role::Button), is_selected: is_chosen.then_some(true), is_whole: true, ..Says::default() })
            .id(name.raw())
    })
}

/// Home in one theme, drawn small from the same values that the real page uses.
fn small_home(theme: Theme, card_size: Size) -> El {
    let part_scale = card_size.w / 128.0;
    let hero = (card_size.h * 0.6).round();
    let posters = HomeShelf::shared().posters();
    let artwork_url = HomeShelf::shared().featured().and_then(|one| one.title.background.or(one.title.poster));
    let title_font = theme.title_font(21.0 * part_scale);
    let poster_corner = theme.poster_corner.min(6.0);
    let poster_boxes: Vec<El> = (0..3).map(|place| {
        let content = match posters.get(place) {
            Some(url) => Artwork::new(Some(url.clone()), size((33.3 * part_scale).ceil(), (57.0 * part_scale).ceil()), ArtShape::Poster).el(),
            None => color(theme.surface),
        };
        content.frame(33.3 * part_scale, 57.0 * part_scale).clip_shape(Shape::rounded(poster_corner)).id(place)
    }).collect();
    let progress = Shape::Capsule.fill(theme.line)
        .overlay_at(Align::LEADING, Shape::Capsule.fill(theme.progress()).width((card_size.w - 18.0 * part_scale) * 0.4))
        .frame(card_size.w - 18.0 * part_scale, 3.0 * part_scale);
    let button = Shape::rounded(theme.corner.min(7.5 * part_scale)).fill(theme.main_back()).frame(card_size.w - 18.0 * part_scale, 15.0 * part_scale);
    zstack(els![
        color(theme.background),
        Artwork { anchor: unit(0.5, 0.15), ..Artwork::new(artwork_url, size(card_size.w, hero), ArtShape::Plain) }.el(),
        faded(&theme.hero_fade).height(hero + 1.0),
        text(if theme.lettering.capitals { "PPLAY" } else { "PPlay" }).font(title_font).fg(theme.hero_text).fixed_size().offset(9.0 * part_scale, card_size.h * 0.4),
        progress.offset(9.0 * part_scale, card_size.h * 0.62),
        button.offset(9.0 * part_scale, card_size.h * 0.66),
        hstack(5.0 * part_scale, poster_boxes).offset(9.0 * part_scale, card_size.h * 0.8),
    ]).align(Align::TOP_LEADING).frame(card_size.w, card_size.h).clip_shape(Shape::rounded(12.0)).env(&THEME, theme).accessibility_hidden(true)
}

// MARK: Accent

fn accent_choice() -> El {
    part(|cx| {
        let (look, theme, margin) = (Look::shared(), cx.theme(), cx.measures().margin());
        let chosen = look.accent();
        let own_tone = Theme::new(look.name(), None, None).own_accent;
        let accents = Look::accents();
        let mut items = vec![swatch(tr!("The theme’s own colour"), own_tone, chosen.is_none(), None)];
        for &(name, tone) in &accents {
            items.push(swatch(tr_known(name), tone, chosen == Some(tone), Some(tone)));
        }
        let is_custom = chosen.is_some_and(|accent| !accents.iter().any(|(_, tone)| *tone == accent));
        let wheel_colors = ["#FF5C5C", "#FFC93C", "#4BE08A", "#45C4FF", "#A07BFF", "#FF5FB0", "#FF5C5C"].map(|hex| Color::from(Tone::read(hex).unwrap_or(Tone::WHITE)));
        let wheel = Shape::Circle.fill(linear(&wheel_colors, Unit::TOP_LEADING, Unit::BOTTOM_TRAILING))
            .padding(6.0).frame(46.0, 46.0)
            .overlay(Shape::Circle.border(if is_custom { theme.ink } else { theme.ink.opacity(0.0) }, 2.0))
            .press_button(|| {
                let Some(window) = MainWindow::shared().window() else { return };
                let now = Look::shared().theme(None).accent.hex();
                let asked = pplay_window::ask_for_colour(&window, &now);
                spawn(async move {
                    if let Some(hex) = asked.await { Look::shared().set_accent(Tone::read(&hex)) }
                });
            })
            .says(Says { label: Some(tr!("Any colour").into()), role: Some(Role::Button), is_selected: is_custom.then_some(true), is_whole: true, ..Says::default() });
        items.push(wheel);
        hstack(12.0, items).pad_x(margin - 6.0)
    })
}

fn swatch(name: String, tone: Tone, is_chosen: bool, value: Option<Tone>) -> El {
    part(move |cx| {
        let theme = cx.theme();
        Shape::Circle.fill(tone)
            .overlay(Shape::Circle.border(Tone::BLACK.opacity(0.18), 1.0))
            .padding(6.0).frame(46.0, 46.0)
            .overlay(Shape::Circle.border(if is_chosen { theme.ink } else { theme.ink.opacity(0.0) }, 2.0))
            .content_shape(Shape::Circle)
            .press_button(move || Look::shared().set_accent(value))
            .says(Says { label: Some(name.clone().into()), role: Some(Role::Button), is_selected: is_chosen.then_some(true), is_whole: true, ..Says::default() })
    })
}

// MARK: Posters

fn poster_size_choice() -> El {
    part(|cx| {
        let (look, theme, margin) = (Look::shared(), cx.theme(), cx.measures().margin());
        let now = look.poster_size();
        let items: Vec<El> = PosterSize::ALL.iter().map(|&poster_size| {
            let (is_chosen, width) = (now == poster_size, 46.0 * poster_size.scale());
            let name = poster_size.name();
            let shape = Shape::rounded(theme.still_corner);
            let pair = hstack(4.0, (0..2).map(|at| {
                Shape::rounded(theme.poster_corner.min(6.0)).fill(if is_chosen { theme.ink } else { theme.muted.opacity(0.45) })
                    .frame(width * 0.72, width * 1.08).id(at)
            }).collect());
            vstack(8.0, els![pair, text(name).lettering(14.0, SemiBold).fg(theme.text)])
                .flex(Flexible { max_w: Some(INF), min_h: Some(104.0), align: Align::BOTTOM, ..flexible() })
                .pad_y(12.0).back(theme.surface, shape.clone())
                .overlay(shape.border(if is_chosen { theme.ink } else { theme.ink.opacity(0.0) }, 2.5))
                .content_shape(Shape::rounded(theme.still_corner))
                .press_button(move || Look::shared().set_poster_size(poster_size))
                .says(Says { label: Some(tr!("%@ posters", name).into()), role: Some(Role::Button), is_selected: is_chosen.then_some(true), is_whole: true, ..Says::default() })
                .id(poster_size.raw())
        }).collect();
        hstack(10.0, items).align(V::Bottom).max_width_at(460.0, H::Leading).pad_x(margin)
    })
}
