//! What the viewer has watched: how much of it, what took most of the time, and all of it by month.

use pplay_logic::core::PastEntry;
use pplay_logic::letterboxd::Letterboxd;
use pplay_logic::past::{PastMonth, PastPage as PastLogic, PastShown, PastWords, Year, YearTitle, YearWords, Years};
use pplay_pictures::Drawing;

use crate::home::{blank_strip, home_section};
use crate::prelude::*;
use crate::title::HasTitleMenu;

/// What the viewer has watched: how much of it, what took most of the time, and all of it by month.
pub struct PastPage { pub is_on_screen: bool }

impl View for PastPage {
    fn body(&self, cx: &mut Cx) -> El {
        let (core, is_on_screen, measures) = (Core::shared(), self.is_on_screen, cx.measures());
        let page = cx.keep(PastLogic::default);
        let is_ready = core.phase.get() == Phase::Ready;
        let shown = page.shown();
        let content = match shown {
            Some(shown) if shown.past.titles.is_empty() => vec![nothing()],
            Some(shown) => content(shown, core),
            None => vec![blank_strip(measures.poster(), false)],
        };
        let (read_page, diary_page) = (page.clone(), page);
        NamedPage { go_back: Some(Rc::new(|| Places::shared().go_back())), limit: Some(measures.grid()), ..NamedPage::new(tr!("What you’ve watched"), content) }.el()
            .task_id((is_on_screen, is_ready), move || { let read_page = read_page.clone(); async move { if is_on_screen { read_page.read(Core::shared()).await } } })
            .on_change(Letterboxd::shared().films(), move |_, _| {
                let page = diary_page.clone();
                spawn(async move { page.has_new_diary(Core::shared()).await });
            })
    }
}

fn content(shown: PastShown, core: &Core) -> Vec<El> {
    let past = shown.past;
    let year_card = Years::shared().year_of(&core.account.get(), Date::now()).map(year_card);
    let most = (past.most.len() > 2).then(|| {
        let items = past.most.clone();
        part(move |cx| {
            let poster = cx.measures().poster();
            home_section(tr!("Most of your time"), strip(items.iter().map(|entry| past_card(entry, poster, true)).collect())).el().pad_top(8.0)
        })
    });
    let months = lazy_vstack(28.0, shown.months.iter().map(month_row).collect()).align(H::Leading).pad_top(8.0);
    els![year_card, figures(&past), most, months]
}

/// From the top to the foot of a page, dark enough for white words in every theme.
pub(super) fn year_tones(title: Option<&YearTitle>) -> [Tone; 2] {
    let Some(title) = title else { return Drawing::new(&TitleRef::default()).tones() };
    let Some(tint) = Pictures::shared().known_tint(title.title.poster.as_ref()) else { return Drawing::new(&title.title).tones() };
    [tint.lit(2.1, 1.3), tint]
}

fn year_card(year: std::sync::Arc<Year>) -> El {
    part(move |cx| {
        let theme = cx.theme();
        let (number, title, count) = (year.number, YearWords::name(year.number), YearWords::count(&year));
        let tones: Vec<Color> = year_tones(year.titles().first()).into_iter().map(Into::into).collect();
        let posters: Vec<El> = year.titles().iter().take(3).enumerate().map(|(place, item)| {
            year_poster(item, size(48.0, 72.0)).z_index(-(place as f64)).id(place)
        }).collect();
        let shape = Shape::rounded(theme.card_corner());
        hstack(12.0, els![
            vstack(3.0, els![
                text(title.as_str()).title_lettering_for(30.0, &title).line_limit(1).minimum_scale_factor(0.6),
                text(count.as_str()).lettering(15.0, SemiBold).fg(Tone::WHITE.opacity(0.8)),
            ]).align(H::Leading).text_align(H::Leading),
            spacer(0.0),
            hstack(-22.0, posters),
            icon(Icon::Right, 18.0),
        ]).fg(Tone::WHITE).pad_x(18.0).pad_y(14.0).flex(Flexible { max_w: Some(560.0), min_h: Some(100.0), ..flexible() })
            .back(linear(&tones, Unit::TOP_LEADING, Unit::BOTTOM_TRAILING), shape)
            .content_shape(Shape::rounded(theme.card_corner()))
            .press_button(move || Places::shared().open_year(number))
            .in_margins()
            .says(Says { label: Some(format!("{title}, {count}").into()), role: Some(Role::Button), is_whole: true, ..Says::default() })
    })
}

pub(super) fn year_poster(title: &YearTitle, poster_size: Size) -> El {
    Artwork { drawing: Some(Drawing::new(&title.title)), ..Artwork::new(title.title.poster.clone(), poster_size, ArtShape::Poster) }.el()
}

fn figures(past: &std::sync::Arc<pplay_logic::core::WatchedPast>) -> El {
    let past = past.clone();
    part(move |cx| {
        let (theme, is_phone, is_large) = (cx.theme(), cx.measures().kind() == MeasuresKind::Phone, cx.text_size().is_accessibility());
        let items: Vec<El> = PastWords::figures(&past).into_iter().enumerate().map(|(place, figure)| {
            let mut count = CountedNumber::new(figure.value);
            count.from = 0.8;
            count.delay = 0.2 + 0.06 * place as f64;
            vstack(0.0, els![
                count.el().title_lettering(if is_phone { 46.0 } else { 72.0 }).line_limit(1).minimum_scale_factor(0.5),
                text(figure.name.as_str()).lettering(if is_phone { 15.0 } else { 17.0 }, SemiBold).fg(theme.muted),
            ]).align(H::Leading).says(Says { is_whole: true, ..Says::default() }).id(place)
        }).collect();
        let row = if is_large { vstack(10.0, items).align(H::Leading) } else { hstack(if is_phone { 26.0 } else { 48.0 }, items).align(V::Top) };
        vstack(10.0, els![
            row,
            PastWords::days(past.seconds).map(|days| text(days.as_str()).lettering(15.0, Regular).fg(theme.muted)),
        ]).align(H::Leading).in_margins().pad_y(6.0)
    })
}

fn month_row(month: &PastMonth) -> El {
    let (name, titles) = (month.name.clone(), month.titles.clone());
    part(move |cx| {
        let poster = cx.measures().poster();
        home_section(name.clone(), strip(titles.iter().map(|entry| past_card(entry, poster, false)).collect())).el()
    }).id(month.id.clone())
}

fn past_card(entry: &PastEntry, poster_size: Size, shows_time: bool) -> El {
    let poster = Poster::from(&entry.title);
    let time = shows_time.then(|| PastWords::time(entry.seconds)).flatten();
    let spoken = PastLogic::spoken(entry, shows_time);
    let (title, art) = (TitleRef::from(&poster), TitleRef::from(&poster));
    part(move |cx| {
        let theme = cx.theme();
        let label = vstack(6.0, els![
            PosterView::new(Some(title.clone())).size(poster_size),
            time.as_ref().map(|time| text(time.as_str()).lettering(14.0, SemiBold).fg(theme.muted)),
        ]).align(H::Leading);
        title_card(title.clone(), { let art = art.clone(); move || TitlePicture::new(art.clone(), poster_size).el() }, label)
            .preview(Some(poster.clone())).el().accessibility_label(spoken.as_str()).title_menu(&poster)
    })
}

fn nothing() -> El {
    notice_with(Icon::Stats, Some(EmptyScene::new(Icon::Stats, vec![])), tr!("Nothing watched yet"),
                tr!("Every film and episode you finish comes together here, month by month."),
                els![ThemeButton::new(ButtonLook::Main).height(50.0).fills().button(|| Places::shared().show(Place::Home), text(tr!("Find something")))])
        .pad_x(24.0).pad_top(60.0)
}
