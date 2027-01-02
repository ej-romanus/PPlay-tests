//! When new episodes of the viewer's series come out: a week at the top, and what comes from the chosen day on.

use pplay_base::tidy::Today;
use pplay_base::{Calendar, Date};
use pplay_logic::calendar::{
    CalendarAnswer, CalendarPage as PageLogic, CalendarShown, CalendarWords, ComingGroup, ComingList, ComingSection, MonthOfYear, MonthPicker as PickerLogic, Week,
    WeekColumns as ColumnsLogic, WeekPager as PagerLogic, Weeks,
};

use crate::home::home_section;
use crate::prelude::*;
use crate::title::HasTitleMenu;

/// When new episodes of the viewer's series come out: a week at the top, and what comes from the chosen day on.
pub struct CalendarPage { pub is_on_screen: bool }

impl View for CalendarPage {
    fn body(&self, cx: &mut Cx) -> El {
        let (core, is_on_screen) = (Core::shared(), self.is_on_screen);
        let (measures, is_large) = (cx.measures(), cx.text_size().is_accessibility());
        let page = cx.keep(PageLogic::default);
        let calendar = Calendar::viewers();
        let (today, day, month) = (page.today(), page.day(), page.month());
        let shown = page.shown(core);
        let is_wide = PageLogic::is_wide(&measures, is_large);

        let buttons = CalendarButtons { page: page.clone(), today, day, shown: shown.clone(), calendar: calendar.clone(), moves_by_week: is_wide, is_on_screen }.el();
        let week = if is_wide {
            WeekColumns { page: page.clone(), today, day, month, shown: shown.clone(), calendar: calendar.clone(), width: PageLogic::limit(true).min(measures.page()) }.el()
        } else {
            WeekStrip { page: page.clone(), today, day, month, shown: shown.clone(), calendar: calendar.clone() }.el()
        }.id(month);

        let answer = shown.answer(today, &calendar, cx.is_offline()).map(|answer| calendar_answer(answer, {
            let page = page.clone();
            Rc::new(move || page.ask_again(Core::shared()))
        }));
        let from_earlier = shown.is_from_earlier().then(|| remark(tr!("The calendar didn’t load, so this is from earlier.")));
        let list = shown.has_list().then(|| {
            let next_page = page.clone();
            els![
                coming_list(day, today, &shown, &calendar, is_wide),
                ThemeButton::new(ButtonLook::Quiet).height(48.0).button(move || next_page.go_to_next_month(), text(shown.to_next(today, &calendar))).in_margins().pad_top(6.0),
            ]
        });

        let (turn_page, take_page, online_page, clock_page) = (page.clone(), page.clone(), page.clone(), page.clone());
        let cal_answer = core.calendar.get();
        NamedPage { go_back: None, limit: Some(PageLogic::limit(is_wide)), aside: Some(buttons), ..NamedPage::new(shown.name(today, &calendar), els![
            week,
            answer,
            from_earlier,
            list,
        ]) }.el()
            .on_change_initial((is_on_screen, month), move |_, (on, _)| turn_page.turn(*on, Core::shared()))
            .on_change_initial(cal_answer, move |_, answer| if let Some(answer) = answer.clone() { take_page.take(answer, Core::shared()) })
            .on_change(core.is_offline.get(), move |_, is_offline| if !is_offline { online_page.is_online_again(Core::shared()) })
            .on_change(Today::shared().start(), move |_, _| clock_page.look_at_clock())
    }
}

fn calendar_answer(answer: CalendarAnswer, try_again: Act) -> El {
    match answer {
        CalendarAnswer::Failed { title, text: words } => {
            notice(Icon::Cloud, title, words, els![ThemeButton::new(ButtonLook::Main).height(50.0).fills().button(move || try_again(), text(tr!("Try again")))])
                .in_margins().pad_top(50.0)
        }
        CalendarAnswer::Nothing { title, text: words } => notice(Icon::Calendar, title, words, els![]).in_margins().pad_y(40.0),
        CalendarAnswer::Blanks => coming_blanks(),
    }
}

// MARK: Buttons and month picker

struct CalendarButtons {
    page: Rc<PageLogic>,
    today: Date,
    day: Date,
    shown: CalendarShown,
    calendar: Calendar,
    moves_by_week: bool,
    is_on_screen: bool,
}

impl View for CalendarButtons {
    fn body(&self, cx: &mut Cx) -> El {
        let (theme, is_choosing) = (cx.theme(), cx.state(|| false));
        let is_away = self.page.is_away();
        let (to_today, prev_week, next_week) = (self.page.clone(), self.page.clone(), self.page.clone());
        let (key_prev, key_next, key_today) = (self.page.clone(), self.page.clone(), self.page.clone());
        let picker_page = self.page.clone();
        let (picker_today, picker_day, picker_shown, picker_cal) = (self.today, self.day, self.shown.clone(), self.calendar.clone());
        let corner = theme.corner.min(23.0);
        let picker_button = icon(Icon::Calendar, 22.0).min_size(46.0, 46.0).back(theme.surface, Shape::rounded(corner))
            .content_shape(Shape::rounded(corner)).press_button(move || is_choosing.set(true))
            .accessibility_label(tr!("Choose a month"))
            .popover(is_choosing.bind(), move || MonthPicker {
                page: picker_page.clone(), today: picker_today, day: picker_day, shown: picker_shown.clone(), calendar: picker_cal.clone(),
                close: Rc::new(move || is_choosing.set(false)),
            }.el());

        let has_keys = self.is_on_screen && !is_choosing.get();
        let keys = has_keys.then(|| zstack(els![
            empty().on_shortcut(Shortcut::new(Key::Left), move || key_prev.move_by_weeks(-1)),
            empty().on_shortcut(Shortcut::new(Key::Right), move || key_next.move_by_weeks(1)),
            empty().on_shortcut(Shortcut::new(Key::Char('t')), move || key_today.go_to_today()),
        ]).accessibility_hidden(true));

        hstack(6.0, els![
            is_away.then(|| word_button(tr!("Today"), 16.0, move || to_today.go_to_today()).transition(Transition::Opacity)),
            self.moves_by_week.then(|| group(els![
                icon_button(tr!("The week before"), Icon::Back, 22.0, move || prev_week.move_by_weeks(-1)),
                icon_button(tr!("The week after"), Icon::Right, 22.0, move || next_week.move_by_weeks(1)),
            ])),
            picker_button,
        ]).fg(theme.text).animation((!cx.reduces_motion()).then(|| Animation::ease_out(0.18)), is_away).background(keys.unwrap_or_else(empty))
    }
}

struct MonthPicker {
    page: Rc<PageLogic>,
    today: Date,
    day: Date,
    shown: CalendarShown,
    calendar: Calendar,
    close: Act,
}

impl View for MonthPicker {
    fn body(&self, cx: &mut Cx) -> El {
        let theme = cx.theme();
        let month = MonthOfYear::of(self.day, &self.calendar);
        let weeks = self.calendar.weeks(month);
        let (prev, next, go_today, close_today) = (self.page.clone(), self.page.clone(), self.page.clone(), self.close.clone());
        let today = self.today;
        let head = hstack(0.0, els![
            icon_button(tr!("The month before"), Icon::Back, 20.0, move || prev.choose(PickerLogic::day(month.moved(-1), today, &Calendar::viewers()))),
            text(CalendarWords::month(month, today, &self.calendar).as_heading()).lettering(19.0, Bold).line_limit(1).minimum_scale_factor(0.6)
                .fill_width(H::Center).says(Says { role: Some(Role::Heading), ..Says::default() }),
            icon_button(tr!("The month after"), Icon::Right, 20.0, move || next.choose(PickerLogic::day(month.moved(1), today, &Calendar::viewers()))),
        ]);
        let weekdays = weeks.first().map(|week| hstack(0.0, week.days.iter().map(|day| {
            text(CalendarWords::weekday(*day, &self.calendar)).lettering(13.0, Medium).line_limit(1).minimum_scale_factor(0.6).fg(theme.muted).fill_width(H::Center)
        }).collect()).text_up_to(TextSize::ACCESSIBILITY1).accessibility_hidden(true));
        let rows: Vec<El> = weeks.iter().enumerate().map(|(at, week)| {
            hstack(0.0, week.days.iter().map(|&day| picker_day_button(self.page.clone(), day, self.day, self.today, month, &self.shown, &self.calendar, self.close.clone())).collect()).id(at)
        }).collect();
        let blanks = (weeks.len()..PickerLogic::ROWS).map(|at| color(Color::CLEAR).height(46.0).accessibility_hidden(true).id(("blank", at))).collect::<Vec<El>>();
        let today_button = ThemeButton::new(ButtonLook::Tinted).height(46.0).fills().button(move || { go_today.go_to_today(); close_today() }, text(tr!("Go to today"))).pad_top(4.0);
        vstack(8.0, els![head, weekdays, rows, blanks, today_button]).padding(16.0).pad_top(22.0).width(356.0).fg(theme.text).back(theme.sheet, Shape::rounded(theme.still_corner))
    }
}

fn picker_day_button(page: Rc<PageLogic>, day: Date, chosen: Date, today: Date, month: MonthOfYear, shown: &CalendarShown, calendar: &Calendar, close: Act) -> El {
    let (is_chosen, episodes) = (day == chosen, shown.found.on(day).len());
    let is_outside = MonthOfYear::of(day, calendar) != month;
    let words = CalendarWords::day_words(day, today, episodes, calendar);
    day_face(day, is_chosen, day == today, episodes > 0, is_outside, calendar, false, true)
        .flex(Flexible { max_w: Some(46.0), min_h: Some(46.0), ..flexible() })
        .background(if is_chosen { chosen_back() } else { empty() })
        .fill_width(H::Center)
        .content_shape(Shape::RECT)
        .press_button(move || { page.choose(day); close() })
        .says(Says { label: Some(words.name.into()), value: (!words.value.is_empty()).then(|| words.value.into()), role: Some(Role::Button), is_selected: is_chosen.then_some(true), is_whole: true, ..Says::default() })
}

// MARK: Week views

#[track_caller]
fn day_face(day: Date, is_chosen: bool, is_today: bool, has_episodes: bool, is_outside: bool, calendar: &Calendar, shows_weekday: bool, shows_mark: bool) -> El {
    let weekday = shows_weekday.then(|| CalendarWords::weekday(day, calendar));
    let number = CalendarWords::number(day, calendar);
    part(move |cx| {
        let (theme, needs_shapes) = (cx.theme(), cx.needs_shapes());
        let colour = |usual: Tone| if is_chosen { theme.on_accent } else if is_outside { theme.muted } else { usual };
        let mark = shows_mark.then(|| Shape::Circle.fill(if !has_episodes { Tone::BLACK.opacity(0.0) } else if is_chosen { theme.on_accent } else { theme.ink }).frame(5.0, 5.0));
        let number_el = text(vec![pplay_ui::Run { text: number.as_str().into(), underline: is_today && needs_shapes, ..Default::default() }])
            .lettering(if shows_weekday { 19.0 } else { 17.0 }, Bold).fg(colour(if is_today { theme.ink } else { theme.text }));
        vstack(4.0, els![
            weekday.as_ref().map(|word| text(word.as_str()).lettering(13.0, Medium).fg(colour(theme.text))),
            number_el,
            mark,
        ]).line_limit(1).minimum_scale_factor(0.6).text_up_to(TextSize::ACCESSIBILITY1)
    })
}

#[track_caller]
fn chosen_back() -> El {
    part(|cx| {
        let theme = cx.theme();
        let shape = Shape::rounded(theme.small_corner);
        shape.clone().fill(theme.accent).overlay(theme.edge.map_or_else(empty, |edge| shape.border(edge, 2.0)))
    })
}

struct WeekStrip {
    page: Rc<PageLogic>,
    today: Date,
    day: Date,
    month: MonthOfYear,
    shown: CalendarShown,
    calendar: Calendar,
}

impl View for WeekStrip {
    fn body(&self, cx: &mut Cx) -> El {
        let margin = cx.measures().margin() - 6.0;
        let week = self.calendar.week(self.day);
        hstack(0.0, week.days.iter().map(|&day| {
            let (is_chosen, episodes, page) = (day == self.day, self.shown.found.on(day).len(), self.page.clone());
            let is_outside = MonthOfYear::of(day, &self.calendar) != self.month;
            let words = CalendarWords::day_words(day, self.today, episodes, &self.calendar);
            day_face(day, is_chosen, day == self.today, episodes > 0, is_outside, &self.calendar, true, true)
                .flex(Flexible { max_w: Some(48.0), min_h: Some(68.0), ..flexible() })
                .background(if is_chosen { chosen_back() } else { empty() })
                .fill_width(H::Center)
                .content_shape(Shape::RECT)
                .press_button(move || page.choose(day))
                .says(Says { label: Some(words.name.into()), value: (!words.value.is_empty()).then(|| words.value.into()), role: Some(Role::Button), is_selected: is_chosen.then_some(true), is_whole: true, ..Says::default() })
        }).collect()).pad_x(margin)
    }
}

struct WeekColumns {
    page: Rc<PageLogic>,
    today: Date,
    day: Date,
    month: MonthOfYear,
    shown: CalendarShown,
    calendar: Calendar,
    width: f64,
}

impl View for WeekColumns {
    fn body(&self, cx: &mut Cx) -> El {
        let (theme, measures) = (cx.theme(), cx.measures());
        let side = ColumnsLogic::side(&measures);
        let pic_size = ColumnsLogic::picture(self.width, &measures);
        let week: Week = self.calendar.week(self.day);
        let pager = PagerLogic::new(self.day, &self.calendar);
        let month_of_week = pager.place(self.day).map_or(self.month, |place| pager.month_of(place));
        hstack(ColumnsLogic::GAP, week.days.iter().map(|&day| {
            let (is_chosen, episodes, page) = (day == self.day, self.shown.found.on(day), self.page.clone());
            let is_outside = MonthOfYear::of(day, &self.calendar) != month_of_week;
            let words = CalendarWords::day_words(day, self.today, episodes.len(), &self.calendar);
            let head = day_face(day, is_chosen, day == self.today, !episodes.is_empty(), is_outside, &self.calendar, true, false)
                .padding(8.0).min_size(48.0, 58.0)
                .background(if is_chosen { chosen_back() } else { empty() })
                .content_shape(Shape::RECT)
                .press_button(move || page.choose(day))
                .says(Says { label: Some(words.name.into()), value: (!words.value.is_empty()).then(|| words.value.into()), role: Some(Role::Button), is_selected: is_chosen.then_some(true), is_whole: true, ..Says::default() });
            let cards = ComingGroup::all(episodes).into_iter().map(|group| coming_card(group, pic_size, None)).collect::<Vec<El>>();
            vstack(16.0, els![head, cards]).align(H::Leading).pad_x(8.0).pad_y(10.0)
                .flex(Flexible { max_w: Some(INF), min_h: Some(ColumnsLogic::LEAST), max_h: Some(INF), align: Align::TOP_LEADING, ..flexible() })
                .background(if is_chosen { Shape::rounded(theme.still_corner).fill(theme.surface) } else { empty() })
        }).collect()).align(V::Top).fixed(false, true).pad_x(side)
    }
}

// MARK: Coming list and cards

fn coming_list(day: Date, today: Date, shown: &CalendarShown, calendar: &Calendar, is_wide: bool) -> El {
    let sections = ComingList::sections(day, today, &shown.found, calendar, is_wide);
    if is_wide {
        vstack(20.0, sections.into_iter().map(|section| coming_strip(section, today, calendar)).collect()).align(H::Leading)
    } else if sections.is_empty() {
        empty()
    } else {
        lazy_vstack(26.0, sections.into_iter().map(|section| day_list(section, today, calendar)).collect()).align(H::Leading)
    }
}

fn coming_strip(section: ComingSection, today: Date, calendar: &Calendar) -> El {
    let calendar = calendar.clone();
    part(move |cx| {
        let card_size = cx.measures().grown(252.0, 142.0);
        let cards = section.days.iter().flat_map(|(_, day)| {
            let label = CalendarWords::day(day.date, today, &calendar);
            ComingGroup::all(&day.episodes).into_iter().map(move |group| coming_card(group, card_size, Some(label.clone())))
        }).collect();
        home_section(section.name.clone(), strip(cards)).el().pad_top(6.0)
    })
}

fn day_list(section: ComingSection, today: Date, calendar: &Calendar) -> El {
    let episodes: Vec<_> = section.days.iter().flat_map(|(_, day)| day.episodes.iter().cloned()).collect();
    let label = section.days.first().map_or(section.name, |(_, day)| CalendarWords::day(day.date, today, calendar));
    part(move |cx| {
        let theme = cx.theme();
        vstack(13.0, els![
            text(label.as_str()).lettering(18.0, Bold).says(Says { role: Some(Role::Heading), ..Says::default() }),
            episodes.is_empty().then(|| text(tr!("No new episodes")).lettering(15.0, Regular).fg(theme.muted)),
            ComingGroup::all(&episodes).into_iter().map(coming_row).collect::<Vec<El>>(),
        ]).align(H::Leading).in_margins()
    })
}

fn coming_row(group: ComingGroup) -> El {
    let (episode, detail, spoken) = (group.first.clone(), CalendarWords::detail_of(&group), CalendarWords::spoken_of(&group));
    let (title, art, card) = (episode.as_ref(), episode.as_ref(), episode.card());
    part(move |cx| {
        let (theme, is_large) = (cx.theme(), cx.text_size().is_accessibility());
        let parts = els![
            TitlePicture::new(art.clone(), size(132.0, 75.0)).wide().shape(ArtShape::SmallStill).anchor(unit(0.5, 0.3)).without_name().el(),
            vstack(3.0, els![
                text(episode.name.as_str()).lettering(16.0, SemiBold).fg(theme.text),
                text(detail.as_str()).lettering(14.0, Regular).fg(theme.muted),
            ]).align(H::Leading).text_align(H::Leading),
        ];
        let body = if is_large { vstack(10.0, parts).align(H::Leading) } else { hstack(14.0, parts) };
        let open = title.clone();
        body.flex(Flexible { max_w: Some(INF), min_h: Some(75.0), align: Align::LEADING, ..flexible() }).content_shape(Shape::RECT)
            .press_button(move || Places::shared().open_title(open.clone()))
            .says(Says { label: Some(spoken.as_str().into()), role: Some(Role::Button), is_whole: true, ..Says::default() })
            .title_menu(&card)
    })
}

fn coming_card(group: ComingGroup, card_size: Size, day: Option<String>) -> El {
    let (episode, detail) = (group.first.clone(), CalendarWords::detail_of(&group));
    let spoken = [Some(CalendarWords::spoken_of(&group)), day.clone()].into_iter().flatten().collect::<Vec<_>>().join(", ");
    let (title, art, card) = (episode.as_ref(), episode.as_ref(), episode.card());
    part(move |cx| {
        let theme = cx.theme();
        let face = vstack(8.0, els![
            TitlePicture::new(art.clone(), card_size).wide().shape(ArtShape::SmallStill).anchor(unit(0.5, 0.3)).without_name().el(),
            vstack(2.0, els![
                text(episode.name.as_str()).lettering(15.0, SemiBold).fg(theme.text),
                text(detail.as_str()).lettering(13.0, Regular).fg(theme.muted),
                day.as_ref().map(|day| text(day.as_str()).lettering(13.0, Regular).fg(theme.muted)),
            ]).align(H::Leading).line_limit(3),
        ]).align(H::Leading).text_align(H::Leading).width_at(card_size.w, H::Leading);
        let open = title.clone();
        PlainPress::LIFT.button(move || Places::shared().open_title(open.clone()), face)
            .says(Says { label: Some(spoken.as_str().into()), role: Some(Role::Button), is_whole: true, ..Says::default() })
            .title_menu(&card)
    })
}

fn coming_blanks() -> El {
    let rows = (0..3).map(|at| {
        hstack(14.0, els![
            title_blank(Some(132.0), 75.0),
            vstack(8.0, els![title_blank(Some(150.0), 15.0), title_blank(Some(90.0), 13.0)]).align(H::Leading),
            spacer(0.0),
        ]).id(at)
    }).collect::<Vec<El>>();
    vstack(13.0, els![title_blank(Some(90.0), 20.0), rows]).align(H::Leading).in_margins()
        .says(Says { label: Some(tr!("Loading").into()), is_whole: true, ..Says::default() })
}
