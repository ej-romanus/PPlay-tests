//! Views that say what they look like, laid out, moved and drawn as SwiftUI does it. See `docs/views.md`.

pub mod anim;
mod cx;
mod el;
mod env;
mod geo;
pub mod host;
pub mod input;
pub mod layout;
mod paint;
pub mod reader;
mod says;
pub mod stage;
pub mod scroll;
mod tree;
mod widgets;

pub use anim::{Animation, Way};
pub use cx::{Cx, Memo, Part, View, memo, part};
pub use el::*;
pub use env::{Env, EnvKey};
pub use geo::{Geo, Placed};
pub use input::{Drag, DragSpec, Dropped, KeyPress, Load, Phase, Shortcut};
pub use layout::{Arranged, Kids, Layout, Prop};
pub use paint::{Look, Painter};
pub use pplay_base::{Bind, Signal, State};
pub use pplay_draw::text::{Cut, Face, Font, Run, Setting, Words};
pub use pplay_draw::{Align, Axis, Cap, Color, Corners, Fill, H, INF, Insets, Join, Line, Path, Picture, Point, Rect, Round, Scene, Size, Stop, Unit, V, Xf, linear, point, rect, size, unit};
pub use says::{Role, Says};
pub use scroll::{Rest, Scroll, ScrollPlace, Scroller, scroll};
pub use widgets::{ButtonRole, Dialog, MenuItem, OVER, OverLook, TextField, choices, menu, menu_is_open, press, text_field, when_menus_close};
pub use tree::{Tree, TreeCell, frame, is_animating, needs_frame, settle, with_animation};
