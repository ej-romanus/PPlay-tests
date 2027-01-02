//! Pictures of the app's own parts in each theme, drawn without a graphics card.
//!
//! `cargo run -p pplay-look --example gallery -- <folder> [theme]`

use pplay_look::*;
use pplay_draw::Renderer;
use pplay_soft::Soft;
use pplay_ui::stage::Stage;

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let folder = std::path::PathBuf::from(args.first().map_or("gallery", String::as_str));
    std::fs::create_dir_all(&folder).expect("the folder");
    Settings::alone();
    Lettering::load();
    for name in ThemeName::ALL {
        if args.get(1).is_some_and(|only| only != name.raw()) { continue }
        pplay_look::Look::shared().set_name(*name);
        for (page, make) in [("parts", parts as fn(&mut Cx) -> El), ("rows", rows), ("named", named)] {
            let window = size(1100.0, 760.0);
            let mut stage = Stage::scaled(window, 1.0, move |_| { let page = part(make); page.env(&MEASURES, Measures::new(window, Insets::default())).themed(Some(Tone::new(28, 52, 60))) });
            stage.draw();
            stage.pass(1.2);
            save(&stage, &folder.join(format!("{}-{page}.png", name.raw())));
        }
    }
}

fn save(stage: &Stage, path: &std::path::Path) {
    let mut soft = Soft::new();
    soft.draw(&stage.scene);
    soft.save(path).expect("the picture");
}

fn title(id: &str, name: &str, kind: &str) -> TitleRef { TitleRef::new(kind, id, name) }

fn parts(cx: &mut Cx) -> El {
    let theme = cx.theme();
    let is_on = cx.state(|| true);
    let words = cx.state(|| String::from("Blade Runner"));
    let button = |look, words: &str| ThemeButton::new(look).height(44.0).button(|| {}, caption(words, Icon::Play, 18.0));
    let left = vstack(14.0, els![
        hstack(10.0, els![button(ButtonLook::Main, "Play"), button(ButtonLook::Quiet, "Trailer"), button(ButtonLook::Tinted, "Resume")]),
        hstack(10.0, els![button(ButtonLook::HeroMain, "Play"), button(ButtonLook::Hero, "More info"), button(ButtonLook::Film, "Skip")]),
        hstack(10.0, els![ThemeButton::new(ButtonLook::Main).pill().button(|| {}, text("Large and round")), ThemeButton::new(ButtonLook::Main).button(|| {}, text("Off")).disabled(true)]),
        hstack(8.0, els![chip("All", true, || {}), chip("Films", false, || {}), ChipFace::new("2026").opens().el(), ChipFace::new("Busy").busy(true).el(), ChipFace::new("").icon(Icon::Star).el()]),
        hstack(8.0, els![icon_button("Back", Icon::Back, 24.0, || {}), icon_button_on("More", Icon::More, 22.0, Some(theme.faint(0.12)), || {}), word_button("Sign out", 16.0, || {}), danger_button("Delete", 16.0, || {}), spinner(32.0, theme.ink), mark(24.0, theme.ink, theme.muted)]),
        text_field(words.bind(), "Search").tint(theme.ink.color()).el().boxed(),
        Facts { facts: vec!["Drama".into(), "2h 11m".into(), "2026".into()], imdb: Some("8.4".into()), metacritic: Some("82".into()) }.el(),
        custom(Wrap::default(), els![["Dolby Vision", "Blu-ray", "HDR10", "HEVC", "Remux", "Atmos"].map(|one| format_badge(&FormatBadge::new(one), 16.0)).to_vec()]),
        remark("A sentence under a card or a field, which says what it does in a few more words than there is room for."),
    ]).align(H::Leading).width_at(520.0, H::Leading);
    let right = vstack(16.0, els![
        card(ruled([
            row_line("Account").icon(Icon::User).value("sam").button(|| {}),
            row_line("Look").icon(Icon::Palette).note("Theme, accent and the size of posters").button(|| {}),
            switch_line(is_on.bind(), line_words("Glances", "A pointer that rests on a card sees more")),
            switch_line(Bind::new(|| false, |_| {}), text("Autoplay")),
            choice_line("Quality", Some(Icon::Film), vec![1080, 2160], Bind::new(|| 2160, |_| {}), |one| format!("{one}p")),
            info_line("Version", "1.0 (1200)"),
        ])),
        hstack(12.0, els![letter_tile("Torrentio", 44.0), addon_tile("Cinemeta", None, 44.0), poster_badge("New"), CountedNumber::new(1284).el().lettering(28.0, Bold)]),
        message(Icon::Info, "Something to know", "With what to do about it, in a sentence or two."),
        notice_with(Icon::Search, Some(EmptyScene::new(Icon::Library, vec![])), "Nothing here yet", "What you keep comes here.", vec![ThemeButton::new(ButtonLook::Main).height(44.0).fills().button(|| {}, text("Find something"))]),
    ]).width(480.0);
    hstack(30.0, els![left, right]).align(V::Top).padding(24.0).fill_all(Align::TOP_LEADING).background(color(theme.background))
}

fn posters() -> Vec<El> {
    let names = ["The Long Way Home", "Dune", "Slow Horses", "Everything Everywhere All at Once", "Heat", "Shōgun", "Arrival", "Severance", "Paddington 2"];
    names.iter().enumerate().map(|(number, name)| {
        let view = PosterView::new(Some(title(&format!("x{number}"), name, if number % 3 == 2 { "series" } else { "movie" }))).new_badge(number == 1);
        let view = if number > 3 { view.line(Some(0.2 * (number - 3) as f64)) } else { view };
        view.el().lift_button(|| {}).id(number)
    }).collect()
}

fn rows(cx: &mut Cx) -> El {
    let (theme, measures) = (cx.theme(), cx.measures());
    let words = vstack(14.0, els![
        TitleName::new("The Long Way Home", None, 54.0, 520.0),
        Facts { facts: vec!["Adventure".into(), "2h 11m".into(), "2026".into()], imdb: Some("7.9".into()), metacritic: None },
        hstack(10.0, els![ThemeButton::new(ButtonLook::HeroMain).pill().button(|| {}, caption("Play", Icon::Play, 20.0)), ThemeButton::new(ButtonLook::Hero).pill().button(|| {}, text("More info"))]),
    ]).align(H::Leading).padding(30.0);
    let content = vstack(measures.row_gap(), els![
        Hero { spread: None, ..Hero::new(title("tt1", "The Long Way Home", "movie"), 330.0, words) },
        vstack(12.0, els![row_head("Popular films").note(Some("this week".into())).open(|| {}), strip(posters())]).align(H::Leading),
        vstack(12.0, els![row_head("Continue watching"), strip(posters())]).align(H::Leading),
    ]).align(H::Leading);
    let _ = theme;
    HeroPage { go_back: Some(Rc::new(|| {})), ..HeroPage::new(330.0, content) }.el()
}

fn named(_: &mut Cx) -> El {
    NamedPage {
        go_back: Some(Rc::new(|| {})), glows: true, aside: Some(chip("Sort", false, || {})),
        ..NamedPage::new("Library", vec![
            card(ruled((0..6).map(|number| row_line(format!("Line {number}")).icon(Icon::Film).value("value").button(|| {}).id(number)))),
            remark("Below it stands what it means."),
            hands_over(false, pplay_ui::empty, || vstack(9.0, (0..3).map(|n| title_blank(None, 14.0).breathes(n).id(n)).collect()).pad_x(32.0)),
        ])
    }.el()
}
