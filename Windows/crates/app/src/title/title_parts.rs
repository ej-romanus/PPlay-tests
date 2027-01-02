//! What the pages of titles are made of.

use crate::prelude::*;
use crate::title::{PageActions, TitleDownload, downloaded};
use pplay_logic::title::{
    ComingLine as Offers, ComingOffer, DearData, EndsLine as Ends, PlayButton, Quality, SourceLine, SourceLineAct, SourceLinePlace, Synopsis as Cutting, TitleAct, TitleAction,
    TitleSources, slow_words, watched_part,
};

// MARK: Play and where it plays from

/// Play, or the way to an add-on where nothing can play without another one.
#[derive(Clone)]
pub struct TitlePlayButton {
    /// With the film or episode that it plays.
    pub title: TitleRef,
    pub sources: Rc<TitleSources>,
    pub label: String,
    /// The same in full words.
    pub spoken: String,
    pub is_over_hero: bool,
    pub play: Act,
    pub find_addon: Act,
}

impl View for TitlePlayButton {
    fn body(&self, cx: &mut Cx) -> El {
        let (is_over, is_here) = (self.is_over_hero, downloaded(&self.title));
        let button = self.sources.step.with(|step| PlayButton::new(step, is_here, self.label.clone(), self.spoken.clone()));
        let act = if button.finds_addon { self.find_addon.clone() } else { self.play.clone() };
        // The same as on Home.
        let style = ThemeButton::new(if is_over { ButtonLook::HeroMain } else { ButtonLook::Main }).height(54.0).padding(if is_over { 26.0 } else { 14.0 });
        let (style, has_pill) = (if is_over { style } else { style.fills() }, cx.measures().has_top_bar());
        (if has_pill { style.pill() } else { style }).button(move || act(), caption(button.label.as_str(), icon_of(button.icon()), 21.0)).accessibility_label(button.spoken)
            // The words stay on one line, and beyond this they would be cut.
            .text_up_to(TextSize::ACCESSIBILITY3).disabled(button.is_off)
    }
}

/// How far the viewer is in something, and what is left of it, beside each other.
pub struct TitlePlaceLine {
    /// What plays, so that the line knows where it was.
    pub id: String,
    pub part: f64,
    /// "29 min left"
    pub words: String,
    /// The same in full words.
    pub spoken: String,
    pub is_over_hero: bool,
}

impl View for TitlePlaceLine {
    fn body(&self, cx: &mut Cx) -> El {
        // Very large letters need the whole width.
        let (theme, is_large, is_over, done) = (cx.theme(), cx.text_size().is_accessibility(), self.is_over_hero, self.part);
        let (id, back, tone) = (self.id.clone(), if is_over { theme.rest() } else { theme.line.into() }, if is_over { theme.hero_play } else { theme.progress() });
        let line = geometry(move |area, _| zstack(els![Shape::Capsule.fill(back), { let width = area.size.w; moving_line(id.as_str(), done, move |done| filled_part(done, width, tone)) }]).align(Align::LEADING))
            .height(4.0).flex(Flexible { min_w: Some(70.0), max_w: Some(if is_over { 170.0 } else { INF }), ..flexible() });
        let words = (!self.words.is_empty()).then(|| text(self.words.as_str()).lettering(15.0, SemiBold).fg(if is_over { theme.hero_muted } else { theme.muted }).line_limit(if is_large { 2 } else { 1 }).layout_priority(1.0));
        let parts = els![line, words];
        let label = if self.words.is_empty() { watched_part(done) } else { self.spoken.clone() };
        if is_large { vstack(8.0, parts).align(H::Leading) } else { hstack(12.0, parts) }
            .flex(Flexible { max_w: Some(if is_over { 440.0 } else { INF }), align: Align::LEADING, ..flexible() }).says(Says { label: Some(label.into()), is_whole: true, ..Says::default() })
    }
}

/// "Ends at 10:41 PM", if it is started now. It is only worked out when the clock goes to the next minute.
#[track_caller]
pub fn ends_line(seconds: f64) -> El {
    part(move |cx| {
        // Its length decides whether something stands beside it, so it has its words from the start.
        let (words, is_seen) = (cx.state(|| Ends::words(seconds, Date::now())), MainWindow::shared().is_seen());
        text(words.get()).lettering(14.0, Medium).line_limit(1).task_id((seconds, is_seen), move || async move {
            loop {
                words.set(Ends::words(seconds, Date::now()));
                pplay_base::sleep(Ends::next(Date::now())).await;
            }
        })
    })
}

/// Which source Play starts, and the way to another one.
#[derive(Clone)]
pub struct TitleSourceLine {
    pub title: TitleRef,
    pub sources: Rc<TitleSources>,
    /// "S1 E2"
    pub episode: Option<String>,
    /// The same in full words.
    pub spoken: Option<String>,
    /// It is a film that nobody can have yet.
    pub is_coming: bool,
    pub is_over_hero: bool,
    pub choose: Act,
    pub ask_again: Act,
}

impl View for TitleSourceLine {
    fn body(&self, cx: &mut Cx) -> El {
        let place = SourceLinePlace { episode: self.episode.as_deref(), spoken: self.spoken.as_deref(), is_coming: self.is_coming, is_here: downloaded(&self.title) };
        let words = self.sources.step.with(|step| SourceLine::new(step, place, DearData::shared().limit()));
        let (choose, ask_again, act) = (self.choose.clone(), self.ask_again.clone(), words.act);
        let face = if self.is_over_hero { in_one_line(cx, &words) } else { in_a_box(cx, &words) };
        let hint = words.action.as_deref().map(Rc::from);
        face.press_button(move || match act { SourceLineAct::Choose => choose(), SourceLineAct::AskAgain => ask_again(), SourceLineAct::Nothing => {} })
            .disabled(words.action.is_none()).says(Says { label: Some(words.label().into()), hint, is_whole: true, ..Says::default() })
    }
}

fn in_a_box(cx: &mut Cx, words: &SourceLine) -> El {
    let (theme, is_large) = (cx.theme(), cx.text_size().is_accessibility());
    let parts = els![
        vstack(1.0, els![
            rolling(words.small.as_str(), words.count).lettering(13.0, Regular).fg(theme.muted),
            match &words.choice { Some(choice) => chosen_source(choice, theme.muted), None => text(words.large.as_str()).lettering(15.0, SemiBold) },
        ]).align(H::Leading).text_align(H::Leading).fill_width(H::Leading),
        words.action.as_deref().map(|action| text(action).lettering(15.0, SemiBold).fg(theme.ink).text_align(H::Trailing)),
    ];
    if is_large { vstack(8.0, parts).align(H::Leading) } else { hstack(12.0, parts) }.fg(theme.text).pad_x(15.0).pad_y(8.0).min_height(56.0).back(theme.surface, Shape::rounded(theme.corner.min(28.0)))
}

fn in_one_line(cx: &mut Cx, words: &SourceLine) -> El {
    let theme = cx.theme();
    let large = || text(words.large.as_str()).lettering(15.0, SemiBold);
    let action = words.action.as_deref().map(|action| {
        // Without a word of its own the small arrow says that there is a list.
        if action == tr!("Change") { icon(Icon::Down, 17.0) } else { text(vec![Run { text: action.into(), underline: true, ..Run::default() }]).lettering(15.0, Bold).pad_leading(6.0) }
    });
    hstack(8.0, els![
        rolling(words.small.as_str(), words.count).fg(theme.hero_muted),
        // As much of it as there is room for.
        match &words.choice { Some(choice) => fits(Some(Axis::Across), els![chosen_source(choice, theme.hero_muted).fixed_size(), large()]), None => large() },
        action,
    ]).lettering(15.0, Regular).line_limit(1).fg(theme.hero_text).min_height(44.0)
}

/// What Play would start: "4K", how it was compressed, its picture, its sound and its size.
fn chosen_source(choice: &SourceChoice, muted: Tone) -> El {
    let facts = &choice.facts;
    custom(Wrap { gap: 9.0, line_gap: 3.0 }, els![
        (facts.quality != Quality::Unknown).then(|| text(facts.quality_name).lettering(15.0, Bold)),
        facts.badges().iter().enumerate().map(|(place, badge)| format_badge(badge, 15.0).id(place)).collect::<Vec<_>>(),
        choice.size_name().map(|size| text(size).lettering(15.0, SemiBold)),
        choice.spoken().filter(|_| choice.is_foreign).map(|spoken| text(spoken).lettering(15.0, Regular).fg(muted)),
    ])
}

// MARK: What it is about

/// What a title is about. Where it is longer than its room, a tap shows the rest.
pub struct Synopsis {
    pub text: Rc<str>,
    pub size: f64,
    pub lines: usize,
    /// A tap on it opens the rest beside it, because there is no room to grow over artwork, and none for a line more.
    pub opens_aside: bool,
}

impl View for Synopsis {
    fn body(&self, cx: &mut Cx) -> El {
        let (theme, is_open) = (cx.theme(), cx.state(|| false));
        // How high it is with so many lines, and with all of them.
        let (short, whole) = (cx.state(|| 0.0), cx.state(|| 0.0));
        let (lines, size, aside, story) = (self.lines, self.size, self.opens_aside, self.text.clone());
        let is_short = Cutting::is_cut(whole.get(), short.get(), lines, aside);
        let words = move || text(story.clone()).lettering(size, Regular).line_spacing((size * 0.15).round()).text_align(H::Leading).fill_width(H::Leading);
        let measured = |words: El, height: State<f64>| words.fixed(false, true).opacity(0.0).accessibility_hidden(true).on_geometry_change(|geo| geo.size.h, move |high| height.set(*high));
        let shown = if !aside {
            let words = words();
            if is_open.get() && is_short { words } else { words.line_limit(if is_short { lines } else { lines + 1 }) }
        } else if is_short {
            let whole_story = words.clone();
            let sheet = theme.sheet;
            let text_tone = theme.text;
            words().line_limit(lines).press_button(move || is_open.set(true))
                .says(Says { label: Some(self.text.clone()), hint: Some(tr!("Show the whole description").into()), is_whole: true, ..Says::default() })
                .popover(is_open.bind(), move || scroll(Axis::Down, whole_story().padding(20.0)).el().flex(Flexible { max_h: Some(420.0), ..flexible() }).width(420.0).fg(text_tone).background(color(sheet)))
        } else {
            words().line_limit(lines)
        };
        let shown = shown.background_at(Align::TOP, zstack(els![measured(words(), whole), measured(words().line_limit(lines), short)]).align(Align::TOP));
        let more = (is_short && !aside).then(|| {
            let (name, spoken) = Cutting::more(is_open.get());
            text(name).lettering(size - 1.0, Bold).fg(theme.ink).flex(Flexible { min_w: Some(44.0), min_h: Some(44.0), align: Align::LEADING, ..flexible() })
                .press_button(move || is_open.update(|is_open| *is_open = !*is_open)).accessibility_label(spoken)
        });
        vstack(0.0, els![shown, more]).align(H::Leading)
    }
}

/// When a series goes on, and the way to be told of it.
pub struct ComingLine {
    pub text: String,
    /// Not where it stands beside other things.
    pub has_margin: bool,
    /// Keeps the series in the library, whose new episodes are told. `None` for a film.
    pub keep: Option<Act>,
}

impl View for ComingLine {
    fn body(&self, cx: &mut Cx) -> El {
        // The viewer asked for it here.
        let (theme, measures, is_told, is_large) = (cx.theme(), cx.measures(), cx.state(|| false), cx.text_size().is_accessibility());
        let when = hstack(9.0, els![icon(Icon::Calendar, 20.0).fg(theme.ink), text(self.text.as_str()).lettering(16.0, SemiBold)]).says(Says { is_whole: true, ..Says::default() });
        let keep = self.keep.clone();
        let offer = Offers::offer(keep.is_some(), wants_episodes(), is_told.get()).map(|offer| {
            let words = |show: Icon| caption(offer.name(), show, 18.0).lettering(16.0, SemiBold);
            match offer {
                ComingOffer::Ask => words(Icon::Bell).fg(theme.ink).min_height(44.0).press_button(move || {
                    if let Some(keep) = &keep { keep() }
                    is_told.set(turn_on_notices());
                }).accessibility_hint(tr!("Turns on notifications for new episodes of the series in your library")),
                ComingOffer::Told => words(Icon::Check).fg(theme.muted).min_height(44.0),
            }
        });
        let parts = els![when, offer];
        if is_large { vstack(0.0, parts).align(H::Leading) } else { hstack(16.0, parts) }.pad_x(if self.has_margin { measures.margin() } else { 0.0 })
    }
}

/// The viewer is told of new episodes. Stands in until there are notices on Windows, `Notices.wanted`.
fn wants_episodes() -> bool { false }

/// Answers whether the viewer will be told. Until there are notices on Windows they can't be, and their page says so, as it does on a Mac that
/// doesn't allow them.
fn turn_on_notices() -> bool { Places::shared().open(SettingsStep::Notices); false }

// MARK: Library, trailer, watched

/// Everything else one can do with a title.
/// - `has_download`: what one takes along isn't beside it already.
#[track_caller]
fn more_menu(of: PageActions, has_download: bool, face: impl Fn(&mut Cx, bool) -> El + 'static) -> El {
    menu(move || {
        let line = |action: TitleAction| { let act = of.act.clone(); MenuItem::new(action.name.as_str(), move || act(&action.act)).icon(icon(icon_of(action.icon), 18.0)) };
        let mut items: Vec<MenuItem> = of.actions.iter().filter(|action| action.is_in_menu()).cloned().map(line).collect();
        if has_download && let Some(action) = of.download.as_ref().map(TitleDownload::action).filter(TitleAction::is_in_menu) { items.push(line(action)) }
        if let Some(page) = of.share.page() {
            let name = of.share.name.clone();
            items.push(MenuItem::new(tr!("Share"), move || share(&page, &name)).icon(icon(Icon::Link, 18.0)));
        }
        items
    }, face).accessibility_label(tr!("More"))
}

/// What a film that was watched to its end changes, one sees once its page is back.
#[track_caller]
fn changing(show: &'static str, size: f64) -> El { catches_up(show, None, Animation::spring(0.34, 0.5), |_| {}, move |show| changing_icon(icon_of(show), size)) }

/// An icon above a word, side by side. Very large text gets a line for each.
pub struct TitleActionRow(pub PageActions);

impl View for TitleActionRow {
    fn body(&self, cx: &mut Cx) -> El {
        let (is_large, of) = (cx.text_size().is_accessibility(), &self.0);
        // The download is always there, as this is what one takes along.
        let shown = of.actions.iter().filter(|action| !action.is_in_menu()).cloned().chain(of.download.as_ref().map(TitleDownload::action));
        let mut all = for_each(shown, |action| action.slot, |action| {
            let (act, label, hint, name) = (of.act.clone(), action_face(&action, is_large), action.hint.clone(), action.name.clone());
            label.press_button(move || act(&action.act)).says(Says { label: Some(name.into()), hint: (!hint.is_empty()).then(|| hint.into()), ..Says::default() })
        });
        all.push(more_menu(of.clone(), false, move |cx, _| PlainPress::PRESS.face(cx, action_face(&TitleAction::new(tr!("More"), "more", 0, TitleAct::AskAboutAll), is_large), false)).id("more"));
        if is_large { vstack(4.0, all).align(H::Leading) } else { hstack(0.0, all).align(V::Top) }
    }
}

#[track_caller]
fn action_face(action: &TitleAction, is_large: bool) -> El {
    let action = action.clone();
    part(move |cx| {
        let theme = cx.theme();
        let sign = changing(action.icon, 25.0).when(!is_large, |sign| sign.height(28.0)).fg(if action.is_on { theme.ink } else { theme.text });
        // One long word gets smaller instead of a break in its middle.
        let name = rolling(action.name.as_str(), action.percent).lettering(13.0, SemiBold).line_limit(if action.name.contains(' ') { 2 } else { 1 }).minimum_scale_factor(0.7)
            .text_align(if is_large { H::Leading } else { H::Center }).fixed(false, !is_large);
        if is_large { hstack(12.0, els![sign, name]) } else { vstack(6.0, els![sign, name]) }.fg(theme.text).pad_x(if is_large { 8.0 } else { 2.0 })
            // From the top, or an icon would stand higher as soon as its name takes two lines.
            .pad_top(if is_large { 0.0 } else { 4.0 })
            .flex(Flexible { max_w: Some(INF), min_h: Some(58.0), align: if is_large { Align::LEADING } else { Align::TOP }, ..flexible() }).content_shape(Shape::RECT)
    })
}

/// The same over artwork, beside Play.
pub fn title_action_buttons(of: &PageActions, has_names: bool, has_pill: bool) -> Vec<El> {
    // The same shape as on Home.
    let style = ThemeButton::new(ButtonLook::Hero).height(54.0).padding(16.0);
    let style = if has_pill { style.pill() } else { style };
    let shown = of.actions.iter().cloned().chain(of.download.as_ref().map(TitleDownload::action)).filter(|action| !action.is_in_menu());
    let mut all = for_each(shown, |action| action.slot, |action| {
        let (act, hint, name) = (of.act.clone(), action.hint.clone(), action.name.clone());
        let sign = changing(action.icon, 23.0);
        // As `caption` has it.
        let label = if has_names { hstack(9.0, els![sign, rolling(name.as_str(), action.percent)]).monospaced_digit() } else { sign };
        let button = style.button(move || act(&action.act), label).says(Says { label: Some(name.as_str().into()), hint: (!hint.is_empty()).then(|| hint.into()), ..Says::default() });
        if has_names { button } else { button.help(name) }
    });
    all.push(more_menu(of.clone(), true, move |cx, _| style.face(cx, icon(Icon::More, 23.0), false)).fixed_size().id("more"));
    all
}

// MARK: While it loads

/// Four lines of text that are on their way.
#[track_caller]
pub fn blank_text() -> El {
    vstack(9.0, els![(0..3).map(|place| title_blank(None, 14.0).id(place)).collect::<Vec<_>>(), title_blank(Some(180.0), 14.0)]).align(H::Leading).breathes(0).pad_y(4.0)
}

/// In the place of a placeholder when an add-on takes long, and as high.
/// - `height`: 44 usually.
#[track_caller]
pub fn slow_line(height: f64, ask_again: Act) -> El {
    part(move |cx| {
        let (theme, ask_again) = (cx.theme(), ask_again.clone());
        hstack(14.0, els![
            text(slow_words()).lettering(15.0, Regular).fg(theme.muted).fixed(false, true),
            word_button(tr!("Try again"), 15.0, move || ask_again()).fixed_size(),
        ]).min_height(height).on_appear(|| announce(&slow_words()))
    }).transition(Transition::Opacity)
}
