//! Where a window goes. Only numbers, so that it can be tested without one. Everything is in the screen's pixels, and y goes down.

use pplay_draw::{Rect, Size, rect, size};

/// As wide as it was, as long as there is room for its height, and with its upper left corner where it was. What `MainWindow.frame` is in the Swift app.
pub fn shaped(frame: Rect, shape: f64, space: Rect, least: Size) -> Rect {
    let mut to = size(frame.w.min(space.w), 0.0);
    to.h = to.w / shape;
    if to.h > space.h { to = size(space.h * shape, space.h) }
    to = size(space.w.min(least.w.max(to.w)).round(), space.h.min(least.h.max(to.h)).round());
    rect(space.x.max(frame.x.min(space.max_x() - to.w)), space.y.max(frame.y.min(space.max_y() - to.h)), to.w, to.h)
}

/// Whether the film can give its shape to a window.
pub fn can_fit(shape: f64) -> bool { shape > 0.2 && shape < 5.0 }

/// Where a window that was at `place` can be seen today. `spaces` are the displays without their taskbars, the first one first. It stays
/// where it is if enough of its top is on one of them to take hold of.
pub fn seen(place: Rect, spaces: &[Rect], least: Size) -> Rect {
    let Some(&first) = spaces.first() else { return place };
    let area = |space: Rect| { let part = space.intersection(place); part.w * part.h };
    let best = spaces.iter().copied().fold(first, |best, space| if area(space) > area(best) { space } else { best });
    let top = rect(place.x, place.y, place.w, 40.0);
    let holds = spaces.iter().any(|space| { let part = space.intersection(top); part.w >= 120.0_f64.min(place.w) && part.h >= 20.0 });
    let to = size(place.w.max(least.w).min(best.w), place.h.max(least.h).min(best.h));
    if holds && to == place.size() { return place }
    if area(best) > 0.0 {
        return rect(place.x.min(best.max_x() - to.w).max(best.x), place.y.min(best.max_y() - to.h).max(best.y), to.w, to.h)
    }
    middle(to, best)
}

pub fn middle(of: Size, space: Rect) -> Rect {
    let to = size(of.w.min(space.w), of.h.min(space.h));
    rect((space.x + (space.w - to.w) / 2.0).round(), (space.y + (space.h - to.h) / 2.0).round(), to.w, to.h)
}

/// Where a small window rests when it was let go near a corner: `margin` away from both edges. `None` when it wasn't.
pub fn corner(frame: Rect, space: Rect, margin: f64, near: f64) -> Option<(f64, f64)> {
    let side = |from: f64, length: f64, start: f64, end: f64| {
        let (first, last) = (start + margin, end - margin - length);
        if (from - first).abs() <= near || from < first { Some(first) } else if (from - last).abs() <= near || from > last { Some(last) } else { None }
    };
    Some((side(frame.x, frame.w, space.x, space.max_x())?, side(frame.y, frame.h, space.y, space.max_y())?))
}

/// Which edges of a window are pulled.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Edges { pub left: bool, pub top: bool, pub right: bool, pub bottom: bool }

/// Keeps the shape while edges are pulled: the other side follows, and what isn't pulled stays where it is.
pub fn pulled(to: Rect, edges: Edges, shape: f64, least: Size) -> Rect {
    let across = edges.left || edges.right;
    let mut width = if across { to.w } else { to.h * shape };
    // At a corner, whichever is pulled further decides.
    if across && (edges.top || edges.bottom) { width = width.max(to.h * shape) }
    width = width.max(least.w).max(least.h * shape).round();
    let height = (width / shape).round();
    rect(if edges.left { to.max_x() - width } else { to.x }, if edges.top { to.max_y() - height } else { to.y }, width, height)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_window_takes_the_shape_of_the_film() {
        let space = rect(0.0, 50.0, 1440.0, 800.0);
        for (shape, width, height) in [(2.39, 1200.0, 502.0), (4.0 / 3.0, 1067.0, 800.0), (0.56, 800.0, 800.0), (1.78, 1200.0, 674.0)] {
            let frame = shaped(rect(100.0, 100.0, 1200.0, 700.0), shape, space, size(800.0, 500.0));
            assert_eq!(frame.size(), size(width, height), "{shape}");
            assert!(frame.y >= space.y && frame.max_y() <= space.max_y() && frame.x == 100.0);
        }
    }

    #[test]
    fn a_kept_place_is_used_only_where_it_can_be_seen() {
        let (one, two, least) = (rect(0.0, 0.0, 1920.0, 1040.0), rect(1920.0, 0.0, 2560.0, 1400.0), size(800.0, 500.0));
        let kept = rect(2200.0, 100.0, 1280.0, 800.0);
        assert_eq!(seen(kept, &[one, two], least), kept);
        // The second display is gone.
        assert_eq!(seen(kept, &[one], least), rect(320.0, 120.0, 1280.0, 800.0));
        // Half outside, but it can be taken hold of.
        let half = rect(-600.0, 200.0, 1280.0, 800.0);
        assert_eq!(seen(half, &[one], least), half);
        // Its top is above the screen.
        assert_eq!(seen(rect(100.0, -300.0, 1280.0, 800.0), &[one], least), rect(100.0, 0.0, 1280.0, 800.0));
        // Larger than what there is now.
        assert_eq!(seen(rect(0.0, 0.0, 2500.0, 1300.0), &[one], least), rect(0.0, 0.0, 1920.0, 1040.0));
        assert_eq!(seen(rect(0.0, 0.0, 10.0, 10.0), &[one], least).size(), least);
        assert_eq!(seen(kept, &[], least), kept);
    }

    #[test]
    fn a_small_window_rests_in_corners() {
        let space = rect(0.0, 0.0, 1000.0, 800.0);
        assert_eq!(corner(rect(480.0, 500.0, 480.0, 270.0), space, 20.0, 96.0), Some((500.0, 510.0)));
        assert_eq!(corner(rect(-200.0, 60.0, 480.0, 270.0), space, 20.0, 96.0), Some((20.0, 20.0)));
        assert_eq!(corner(rect(250.0, 500.0, 480.0, 270.0), space, 20.0, 96.0), None);
    }

    #[test]
    fn a_pulled_edge_keeps_the_shape() {
        let none = Edges { left: false, top: false, right: false, bottom: false };
        let least = size(240.0, 100.0);
        assert_eq!(pulled(rect(0.0, 0.0, 640.0, 270.0), Edges { right: true, ..none }, 16.0 / 9.0, least), rect(0.0, 0.0, 640.0, 360.0));
        assert_eq!(pulled(rect(0.0, 0.0, 480.0, 360.0), Edges { bottom: true, ..none }, 16.0 / 9.0, least), rect(0.0, 0.0, 640.0, 360.0));
        // The lower right corner stays.
        assert_eq!(pulled(rect(100.0, 100.0, 640.0, 300.0), Edges { left: true, top: true, ..none }, 16.0 / 9.0, least), rect(100.0, 40.0, 640.0, 360.0));
        assert_eq!(pulled(rect(0.0, 0.0, 10.0, 10.0), Edges { right: true, ..none }, 2.0, least), rect(0.0, 0.0, 240.0, 120.0));
    }
}
