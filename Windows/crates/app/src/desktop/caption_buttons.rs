//! Minimise, maximise and close. The window has no title bar to see: PPlay's own bar goes up to its edge, with these three at its end.

use pplay_window::Zone;

use crate::prelude::*;

/// What `TitleBar` is in the Swift app. There the three buttons are on the other side.
pub struct TitleBar;

impl TitleBar {
    const BUTTON: f64 = 46.0;
    /// Close's own, as in every other window.
    const RED: Tone = Tone::new(196, 43, 28);

    /// What the three take of the bar, from the window's edge. A window that fills the screen has none.
    pub fn buttons() -> f64 { if MainWindow::shared().fills_screen() { 0.0 } else { 3.0 * TitleBar::BUTTON } }
    /// Below them. The film's controls begin there.
    pub fn below() -> f64 { if MainWindow::shared().fills_screen() { 0.0 } else { 40.0 } }
}

/// - `height`: of the bar they stand in. They reach from its upper to its lower edge, so that they are hit in the window's corner too.
/// - `ink`: of their signs.
#[track_caller]
pub fn caption_buttons(height: f64, ink: Tone) -> El {
    part(move |_| {
        let window = MainWindow::shared();
        if window.fills_screen() { return empty() }
        let middle = if window.is_maximized() { Sign::Restore } else { Sign::Maximize };
        hstack(0.0, els![CaptionButton { sign: Sign::Minimize, height, ink }, CaptionButton { sign: middle, height, ink }, CaptionButton { sign: Sign::Close, height, ink }])
    })
}

#[derive(Clone, Copy, PartialEq)]
enum Sign { Minimize, Maximize, Restore, Close }

#[derive(PartialEq)]
struct CaptionButton { sign: Sign, height: f64, ink: Tone }

impl View for CaptionButton {
    fn body(&self, cx: &mut Cx) -> El {
        let (is_over, is_pressed, is_front) = (cx.state(|| false), cx.state(|| false), MainWindow::shared().is_focused());
        let (zone, name) = match self.sign {
            Sign::Minimize => (Zone::Minimize, tr!("Minimize")),
            Sign::Maximize => (Zone::Maximize, tr!("Maximize")),
            Sign::Restore => (Zone::Maximize, tr!("Restore")),
            Sign::Close => (Zone::Close, tr!("Close")),
        };
        let is_red = self.sign == Sign::Close && is_over.get();
        let back = match (self.sign, is_over.get(), is_pressed.get()) {
            (_, false, _) => self.ink.opacity(0.0),
            (Sign::Close, true, false) => TitleBar::RED,
            (Sign::Close, true, true) => TitleBar::RED.opacity(0.85),
            (_, true, false) => self.ink.opacity(0.1),
            (_, true, true) => self.ink.opacity(0.06),
        };
        let ink = if is_red { Tone::WHITE } else if is_front || is_over.get() { self.ink } else { self.ink.opacity(0.5) };
        // The window itself does what they say, so that Windows' own ways to place a window open from the middle one.
        sign(self.sign).stroke(ink, Line::new(1.0)).frame(10.0, 10.0).frame(TitleBar::BUTTON, self.height).back(back, Shape::RECT).content_shape(Shape::RECT).window_zone(zone)
            .on_hover(move |is| { is_over.set(is); if !is { is_pressed.set(false) } }).button_pressing(move |is| is_pressed.set(is), || {})
            .says(Says { label: Some(name.into()), role: Some(Role::Button), is_whole: true, ..Says::default() })
    }
    fn same(&self, other: &Self) -> bool { self == other }
}

fn sign(of: Sign) -> Shape {
    Shape::path(move |area| {
        let (mut path, x, y) = (Path::new(), area.x, area.y);
        match of {
            Sign::Minimize => { path.move_to(x, y + 5.5).line_to(x + 10.0, y + 5.5); }
            Sign::Maximize => { path.rounded(rect(x + 0.5, y + 0.5, 9.0, 9.0), Corners::circular(1.5)); }
            Sign::Restore => {
                path.rounded(rect(x + 0.5, y + 2.5, 7.0, 7.0), Corners::circular(1.5));
                path.move_to(x + 2.5, y + 0.5);
                path.line_to(x + 8.0, y + 0.5);
                path.quad_to(point(x + 9.5, y + 0.5), point(x + 9.5, y + 2.0));
                path.line_to(x + 9.5, y + 7.5);
            }
            Sign::Close => {
                path.move_to(x + 0.5, y + 0.5);
                path.line_to(x + 9.5, y + 9.5);
                path.move_to(x + 9.5, y + 0.5);
                path.line_to(x + 0.5, y + 9.5);
            }
        }
        path
    })
}
