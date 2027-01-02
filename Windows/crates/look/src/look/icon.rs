//! The design's icons and PPlay's mark. They take the colour of the text around them.

use pplay_logic::look::Tone;
use pplay_pictures::Icon;
use pplay_ui::{Color, Cx, El, Role, Says, Transition, View, els, hstack, image, moving, part, text, zstack, Animation, Path, Shape, with_animation};

use crate::env::LookCx;

#[derive(PartialEq)]
struct IconView { icon: Icon, size: f64 }

/// An icon that grows with the text beside it. 24 is the usual size.
#[track_caller]
pub fn icon(icon: Icon, size: f64) -> El { IconView { icon, size }.el() }

impl View for IconView {
    fn body(&self, cx: &mut Cx) -> El {
        let (size, letters, scale) = (cx.scaled(self.size), cx.letters(), cx.display_scale());
        let size = if letters == 1.0 { size } else { (size * letters).round() };
        image(self.icon.picture(size, scale), scale).frame(size, size).accessibility_hidden(true)
    }
    fn same(&self, other: &Self) -> bool { self == other }
}

/// Any picture of the icons' list by its name, such as "mark-dolby", as large as it goes in this box. It doesn't grow.
#[track_caller]
pub fn named_icon(name: &'static str, width: f64, height: f64) -> El {
    part(move |cx| {
        let scale = cx.display_scale();
        let Some(picture) = pplay_pictures::icon(name, width, height, scale) else { return pplay_ui::empty() };
        image(picture, scale).accessibility_hidden(true)
    })
}

/// PPlay's mark: a P made of a stem and a play triangle, twice.
#[track_caller]
pub fn mark(height: f64, front: impl Into<Color>, back: impl Into<Color>) -> El {
    zstack(els![mark_half("icon-markback", height).fg(back.into()), mark_half("icon-markfront", height).fg(front.into())]).accessibility_hidden(true)
}

/// One of its halves, "icon-markback" or "icon-markfront", as large as the whole mark.
#[track_caller]
pub fn mark_half(name: &'static str, height: f64) -> El {
    let width = height * 1.18;
    part(move |cx| {
        let scale = cx.display_scale();
        pplay_pictures::stretched(name, width, height, scale).map_or_else(pplay_ui::empty, |picture| image(picture, scale).stretched().frame(width, height))
    })
}

/// The mark where it stands for the app. It has no name beside it, and only a screen reader says one.
#[track_caller]
pub fn logo(height: f64, front: Tone, back: Tone) -> El {
    mark(height, front, back).says(Says { label: Some("PPlay".into()), role: Some(Role::Image), is_whole: true, ..Says::default() })
}

/// An icon that makes way for another with a small jump.
#[track_caller]
pub fn changing_icon(now: Icon, size: f64) -> El {
    part(move |cx| {
        let coming = if cx.reduces_motion() { Transition::Opacity } else { Transition::scale(0.3).and(Transition::Opacity) };
        // Both are there for a moment, one on the other.
        zstack(els![icon(now, size).transition(coming).id(now)]).animation(Animation::spring(0.34, 0.5), now)
    })
}

/// An icon and a word, as they stand on a button. 21 is the icon's usual size.
#[track_caller]
pub fn caption(words: impl Into<pplay_ui::Words>, icon: Icon, size: f64) -> El { hstack(9.0, els![changing_icon(icon, size), text(words)]) }

/// Something goes on that takes a while: Apple's wheel of eight petals, which goes round once a second. 16 is its small size, 32 the usual one.
#[track_caller]
pub fn spinner(size: f64, tone: impl Into<Color>) -> El {
    let tone = tone.into();
    part(move |cx| {
        let turn = cx.state(|| 0.0);
        moving(&[turn.get()], move |now| {
            let turn = now[0];
            pplay_ui::canvas(move |painter, area| {
                let (middle, whole) = (area.w / 2.0, area.w / 2.0);
                let mut petal = Path::new();
                petal.rounded(pplay_ui::rect(-whole * 0.11, -whole, whole * 0.22, whole * 0.5), pplay_ui::Corners::circular(whole * 0.11));
                for place in 0..8 {
                    // The one that leads is whole, and each one behind it is paler.
                    let behind = (turn * 8.0 - place as f64).rem_euclid(8.0) / 8.0;
                    let way = pplay_ui::Xf::moved(middle, middle).then_in(pplay_ui::Xf::turned(place as f64 * 45.0));
                    painter.changed(way, |painter| painter.path(&petal, tone.opacity(0.16 + 0.74 * (1.0 - behind))));
                }
            })
        }).frame(size, size).on_appear(move || with_animation(Animation::linear(1.0).repeat_forever(false), || turn.set(1.0)))
            .says(Says { role: Some(Role::Progress), is_whole: true, ..Says::default() })
    })
}

/// Everything above its lower edge.
pub fn up_from_below() -> Shape { Shape::path(|area| { let mut path = Path::new(); path.rect(pplay_ui::rect(area.x, area.y - 2000.0, area.w, area.h + 2000.0)); path }) }
