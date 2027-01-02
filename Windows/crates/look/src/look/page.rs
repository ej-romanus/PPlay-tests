//! The frames of pages. A window for PPlay always has the bar at its top, so a page begins below that, and the bar has the way back.

use std::cell::Cell;
use std::rc::Rc;

use pplay_logic::look::{Look, Theme, Tone};
use pplay_ui::{Act, Align, El, Flexible, H, Says, Shortcut, Side, Transition, Unit, color, els, fill, flexible, hstack, part, spacer, text, vstack};
use pplay_window::Key;

use crate::env::LookCx;
use crate::look::{Letters, Regular, big_title};
use crate::motion::{Glances, Motion, page_scroll};

/// A page with large artwork at the top. In a window it begins below the bar there.
///
/// `HeroPage { go_back: Some(back), ..HeroPage::new(measures.title_hero(), content) }.el()`
#[derive(Clone)]
pub struct HeroPage {
    /// How high the artwork is.
    pub hero: f64,
    /// Nothing covers this page, so it decides how the window's own buttons look.
    pub is_on_screen: bool,
    /// `None` for a page that nothing leads back from.
    pub go_back: Option<Act>,
    /// Escape belongs to something on it.
    pub keeps_keys: bool,
    /// Comes back at the top as soon as the page is moved towards its top, from wherever it is.
    pub returning: Option<El>,
    /// One below the other.
    pub content: El,
}

impl HeroPage {
    pub fn new(hero: f64, content: El) -> HeroPage { HeroPage { hero, is_on_screen: true, go_back: None, keeps_keys: false, returning: None, content } }

    #[track_caller]
    pub fn el(self) -> El {
        part(move |cx| {
            let (theme, measures, is_still) = (cx.theme(), cx.measures(), cx.reduces_motion());
            // Hardly anything of the artwork's colour is left at the top, and the page was last moved towards its top.
            let (is_past_glow, is_returning, last) = (cx.state(|| false), cx.state(|| false), cx.keep(|| Cell::new(0i64)));
            // How far the artwork's colour goes down the page.
            let glow = self.hero + 220.0;
            let watch = {
                // Only the answer changes the page, not every step of the scrolling. About a quarter of the colour is left there.
                let line = color(Tone::BLACK.opacity(0.0)).height(1.0).on_geometry_change(move |area| area.in_scroll.y < -glow * 0.72, move |is| is_past_glow.set(*is));
                // In steps, so that a trembling finger doesn't count.
                line.when(self.returning.is_some(), |line| line.on_geometry_change(|area| (area.in_scroll.y / 40.0).round() as i64, move |step| {
                    let (step, is_up) = (*step, *step > last.get());
                    last.set(step);
                    // Near the top, what comes back is there by itself.
                    if is_up != is_returning.peek() || step > -4 { is_returning.set(is_up && step <= -4) }
                }))
            };
            let page = self.content.clone().pad_top(measures.top()).fill_width(H::Leading).pad_bottom(measures.below())
                .background_at(Align::TOP, if theme.glow != theme.background { glow_of(&theme, glow) } else { pplay_ui::empty() })
                .background_at(Align::TOP, watch);
            let card = self.returning.clone().filter(|_| is_returning.get()).map(|card| {
                let tone = if is_past_glow.get() { theme.background } else { theme.glow };
                card.pad_top(measures.top()).background(strip_ground(tone).animation(Motion::page(is_still), is_past_glow.get()))
                    .transition(if is_still { Transition::Opacity } else { Transition::Move(Side::Top).and(Transition::Opacity) })
            });
            let (is_on_screen, tells) = (self.is_on_screen, is_past_glow.get());
            page_scroll(self.go_back.is_none(), page).background(color(theme.background)).overlay_at(Align::TOP, vstack(0.0, els![card]))
                .animation(Motion::page(is_still), is_returning.get()).escapes(self.go_back.clone(), is_on_screen && !self.keeps_keys)
                // The next page says it for itself, so nothing is said when this one goes.
                .on_change_initial(is_on_screen.then_some(tells), |_, is| if let Some(is) = *is { Look::shared().is_past_glow.set(is) })
                .on_change_initial(is_on_screen, |_, is| if *is { Look::shared().is_over_artwork.set(false) })
        })
    }
}

/// The artwork's colour at the top of the page, going over into the page's own. It moves with the page, and goes on above it for whoever pulls the
/// page down.
#[track_caller]
fn glow_of(theme: &Theme, height: f64) -> El {
    let steps = [(1.0, 0.0), (0.9, 0.2), (0.62, 0.45), (0.28, 0.7), (0.08, 0.88), (0.0, 1.0)].map(|(part, at)| pplay_logic::look::Stop { tone: theme.background.mixed(theme.glow, part), at });
    vstack(0.0, els![color(theme.glow).height(1000.0), fill(pplay_logic::look::Fade::fill_of(&steps, false)).height(height)]).offset(0.0, -1000.0).height_at(0.0, Align::TOP).accessibility_hidden(true)
}

/// Behind what stays at the top while the page moves away under it, with a soft lower edge.
#[track_caller]
pub fn strip_ground(tone: Tone) -> El {
    color(tone).overlay_at(Align::BOTTOM, fill(pplay_ui::linear(&[tone.color(), tone.opacity(0.0).color()], Unit::TOP, Unit::BOTTOM)).height(16.0).offset(0.0, 16.0)).allows_hit_testing(false)
}

/// What stands beside the name of a page about someone: their picture on its left, and who they are below it.
#[derive(Clone, Default)]
pub struct NameLead { pub picture: Option<El>, pub width: f64, pub note: Option<Rc<str>> }

/// A page with its name at the top, such as Library or Settings.
///
/// `NamedPage { aside: Some(button), ..NamedPage::new(tr!("Library"), content) }.el()`
#[derive(Clone)]
pub struct NamedPage {
    pub name: Rc<str>,
    /// `None` for a page that nothing leads back from.
    pub go_back: Option<Act>,
    /// Text and lists are hard to read when they are wider than this. Usually 720, and more where the words are larger.
    pub limit: Option<f64>,
    /// The top has the colour of the page's picture.
    pub glows: bool,
    /// What stands beside the name begins right after it and has the rest of the line.
    pub has_wide_aside: bool,
    pub lead: Option<NameLead>,
    /// Beside the name.
    pub aside: Option<El>,
    /// Below each other, with 20 between them.
    pub content: Vec<El>,
}

impl NamedPage {
    pub fn new(name: impl Into<Rc<str>>, content: Vec<El>) -> NamedPage { NamedPage { name: name.into(), go_back: None, limit: None, glows: false, has_wide_aside: false, lead: None, aside: None, content } }

    #[track_caller]
    pub fn el(self) -> El {
        part(move |cx| {
            let (theme, measures) = (cx.theme(), cx.measures());
            let widest = self.limit.unwrap_or_else(|| (720.0 * measures.letters()).round());
            let room = widest.min(measures.page()) - 2.0 * measures.margin();
            let mut all = vec![self.head(room, &theme).pad_x(measures.margin()).id("head")];
            all.extend(self.content.iter().cloned());
            let page = vstack(20.0, all).align(H::Leading).flex(Flexible { max_w: Some(widest), align: Align::LEADING, ..flexible() }).fill_width(H::Center)
                .pad_top(measures.top() + 8.0).pad_bottom(measures.below())
                .background_at(Align::TOP, if self.glows && theme.glow != theme.background { glow_of(&theme, 420.0) } else { pplay_ui::empty() });
            page_scroll(self.go_back.is_none(), page).background(color(theme.background)).escapes(self.go_back.clone(), true)
        })
    }

    fn head(&self, room: f64, theme: &Theme) -> El {
        if let Some(lead) = &self.lead { return self.led_by(lead, room, theme) }
        match &self.aside {
            Some(aside) if self.has_wide_aside => hstack(16.0, els![self.title(room).fixed_size(), aside.clone().fill_width(H::Leading)]).min_height(46.0),
            Some(aside) => hstack(4.0, els![self.title(room), spacer(8.0), aside.clone()]).min_height(46.0),
            None => hstack(4.0, els![self.title(room), spacer(8.0)]).min_height(46.0),
        }
    }

    fn led_by(&self, lead: &NameLead, room: f64, theme: &Theme) -> El {
        let beside = if lead.picture.is_none() { 0.0 } else { lead.width + 22.0 };
        hstack(22.0, els![
            lead.picture.clone(),
            vstack(8.0, els![
                big_title(self.name.clone(), 38.0, (room - beside).max(120.0), false),
                lead.note.clone().map(|note| text(note).lettering(17.0, Regular).fg(theme.muted).line_limit(2).fixed(false, true)),
            ]).align(H::Leading),
        ])
    }

    /// A long name gets more lines, unless something stands beside it.
    fn title(&self, room: f64) -> El {
        if self.aside.is_none() { return big_title(self.name.clone(), 38.0, room.max(120.0), false) }
        text(self.name.clone()).title_lettering_for(38.0, &self.name).line_limit(1).minimum_scale_factor(0.6).says(Says { role: Some(pplay_ui::Role::Heading), ..Says::default() })
    }
}

pub trait Escapes {
    /// The way back of a keyboard and of a mouse's side button: Escape, and Ctrl+[.
    /// - `is_free`: nothing on the page needs Escape for itself.
    fn escapes(self, go_back: Option<Act>, is_free: bool) -> El;
}

impl Escapes for El {
    #[track_caller]
    fn escapes(self, go_back: Option<Act>, is_free: bool) -> El {
        let Some(go_back) = go_back else { return self };
        part(move |cx| {
            let (is_under_film, is_open, act) = (cx.is_under_film(), Glances::shared().now().is_some(), go_back.clone());
            if !is_free || is_under_film || is_open { return self.clone() }
            self.clone().background(pplay_ui::empty().on_shortcut(Shortcut::new(Key::Escape), move || act()))
        })
    }
}
