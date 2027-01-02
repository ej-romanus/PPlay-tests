//! Two fingers on a trackpad. As a wheel, they would have no beginning and no end, and would jump. DirectManipulation tells when they touch,
//! move and let go, and rolls on as the viewer knows it from other apps.
//!
//! Adapted from GPUI's `window/direct_manipulation.rs` (Apache-2.0, see NOTICE). Changed: the phases of a trackpad, and that it only works
//! while fingers are on it or it rolls.

use std::cell::{Cell, RefCell};
use std::rc::Rc;

use windows::Win32::Foundation::{E_POINTER, HWND, POINT, RECT};
use windows::Win32::Graphics::DirectManipulation::*;
use windows::Win32::System::Com::{CLSCTX_INPROC_SERVER, CoCreateInstance};
use windows::Win32::UI::Input::Pointer::GetPointerType;
use windows::Win32::UI::WindowsAndMessaging::{GetCursorPos, POINTER_INPUT_TYPE, PT_TOUCHPAD};
use windows::core::{Ref, Result, implement};

use super::{Window, input, office};
use crate::{Event, WheelPhase};

/// Nothing of this size is ever seen. It only gives the fingers something to move.
const SIDE: i32 = 1000;

pub(crate) struct Trackpad {
    manager: IDirectManipulationManager,
    updates: IDirectManipulationUpdateManager,
    view: IDirectManipulationViewport,
    cookie: u32,
    hwnd: HWND,
    shared: Rc<Shared>,
}

/// What the fingers did since it was last looked at.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum Did { Scroll { dx: f32, dy: f32, phase: WheelPhase }, Pinch(f32) }

#[derive(Default)]
struct Shared { hwnd: Cell<isize>, track: RefCell<Track>, touches: Cell<bool>, runs: Cell<bool> }

impl Shared {
    /// The fingers came while the thread slept. From now on it looks with every picture.
    fn wake(&self) { if let Some(window) = office().list().into_iter().find(|window| window.handle() == self.hwnd.get()) { window.wake_for_trackpad() } }
}

impl Trackpad {
    pub(super) fn new(window: &Window) -> Result<Trackpad> {
        let hwnd = window.hwnd();
        unsafe {
            let manager: IDirectManipulationManager = CoCreateInstance(&DirectManipulationManager, None, CLSCTX_INPROC_SERVER)?;
            let updates: IDirectManipulationUpdateManager = manager.GetUpdateManager()?;
            let view: IDirectManipulationViewport = manager.CreateViewport(None, hwnd)?;
            view.ActivateConfiguration(DIRECTMANIPULATION_CONFIGURATION_INTERACTION | DIRECTMANIPULATION_CONFIGURATION_TRANSLATION_X
                | DIRECTMANIPULATION_CONFIGURATION_TRANSLATION_Y
                | DIRECTMANIPULATION_CONFIGURATION_TRANSLATION_INERTIA | DIRECTMANIPULATION_CONFIGURATION_RAILS_X | DIRECTMANIPULATION_CONFIGURATION_RAILS_Y
                | DIRECTMANIPULATION_CONFIGURATION_SCALING)?;
            view.SetViewportOptions(DIRECTMANIPULATION_VIEWPORT_OPTIONS_MANUALUPDATE | DIRECTMANIPULATION_VIEWPORT_OPTIONS_DISABLEPIXELSNAPPING)?;
            view.SetViewportRect(&RECT { left: 0, top: 0, right: SIDE, bottom: SIDE })?;
            manager.Activate(hwnd)?;
            view.Enable()?;
            let shared = Rc::new(Shared::default());
            shared.hwnd.set(window.handle());
            let listener: IDirectManipulationViewportEventHandler = Listener { shared: shared.clone() }.into();
            let cookie = view.AddEventHandler(Some(hwnd), &listener)?;
            updates.Update(None)?;
            Ok(Trackpad { manager, updates, view, cookie, hwnd, shared })
        }
    }

    /// A new contact. If it is on a trackpad, this takes it over.
    pub(super) fn take(&self, pointer: u32) {
        let mut kind = POINTER_INPUT_TYPE::default();
        unsafe { if GetPointerType(pointer, &mut kind).is_ok() && kind == PT_TOUCHPAD { let _ = self.view.SetContact(pointer); } }
    }

    /// Whether it has to be looked at with every picture: fingers are on it, it rolls, or it goes back to where it began.
    pub(super) fn is_busy(&self) -> bool { self.shared.touches.get() || self.shared.runs.get() }

    pub(super) fn follow(&self, window: &Window) {
        unsafe { let _ = self.updates.Update(None); }
        loop {
            let did = self.shared.track.borrow_mut().did.pop_front();
            let Some(did) = did else { return };
            let mut at = POINT::default();
            unsafe { let _ = GetCursorPos(&mut at); }
            let (at, scale) = (window.point_on_screen(at.x, at.y), window.scale());
            window.tell(match did {
                Did::Scroll { dx, dy, phase } => Event::Wheel { at, dx: dx as f64 / scale, dy: dy as f64 / scale, phase, mods: input::mods() },
                Did::Pinch(by) => Event::Pinch { at, by: by as f64 },
            });
        }
    }
}

impl Drop for Trackpad {
    fn drop(&mut self) {
        unsafe {
            let _ = self.view.Stop();
            let _ = self.view.RemoveEventHandler(self.cookie);
            let _ = self.view.Abandon();
            let _ = self.manager.Deactivate(self.hwnd);
        }
    }
}

/// Makes the phases of a trackpad of what DirectManipulation says.
#[derive(Default)]
struct Track { did: std::collections::VecDeque<Did>, kind: Kind, scale: f32, x: f32, y: f32, rolls: bool }

#[derive(Clone, Copy, Default, PartialEq)]
enum Kind { #[default] None, Scroll, Pinch }

impl Track {
    fn moved(&mut self, scale: f32, x: f32, y: f32) {
        if scale <= 0.0 { return }
        let before = if self.scale == 0.0 { 1.0 } else { self.scale };
        let (dx, dy) = (x - self.x, y - self.y);
        let is_same = |one: f32, other: f32| (one - other).abs() < 1e-5;
        if is_same(scale, before) && is_same(dx, 0.0) && is_same(dy, 0.0) { return }
        (self.scale, self.x, self.y) = (scale, x, y);
        // Fingers that pinch also move a little. What began as a pinch stays one, and a pinch may begin with a little way.
        if !is_same(scale, 1.0) && self.kind != Kind::Pinch { self.lifted(); self.kind = Kind::Pinch }
        if self.kind == Kind::Pinch { if !is_same(scale, before) { self.did.push_back(Did::Pinch(scale / before)) } return }
        let phase = if self.rolls { WheelPhase::Rolling } else if self.kind == Kind::None { WheelPhase::Began } else { WheelPhase::Moved };
        self.kind = Kind::Scroll;
        self.did.push_back(Did::Scroll { dx, dy, phase });
    }

    /// The fingers left.
    fn lifted(&mut self) {
        if self.kind == Kind::Scroll && !self.rolls { self.did.push_back(Did::Scroll { dx: 0.0, dy: 0.0, phase: WheelPhase::Ended }) }
    }

    fn rolls(&mut self) { self.lifted(); self.rolls = true }

    /// Everything stands still. Returns whether the view has to go back to where it began.
    fn stopped(&mut self) -> bool {
        self.lifted();
        // The last one of these has no way left, so the app knows that it is over.
        if self.rolls && self.kind == Kind::Scroll { self.did.push_back(Did::Scroll { dx: 0.0, dy: 0.0, phase: WheelPhase::Rolling }) }
        let moved = self.x != 0.0 || self.y != 0.0 || !matches!(self.scale, 0.0 | 1.0);
        *self = Track { did: std::mem::take(&mut self.did), ..Track::default() };
        moved
    }
}

#[implement(IDirectManipulationViewportEventHandler, IDirectManipulationInteractionEventHandler)]
struct Listener { shared: Rc<Shared> }

impl IDirectManipulationViewportEventHandler_Impl for Listener_Impl {
    fn OnViewportStatusChanged(&self, view: Ref<IDirectManipulationViewport>, now: DIRECTMANIPULATION_STATUS, before: DIRECTMANIPULATION_STATUS) -> Result<()> {
        if now == before { return Ok(()) }
        self.shared.runs.set(matches!(now, DIRECTMANIPULATION_RUNNING | DIRECTMANIPULATION_INERTIA));
        let goes_back = {
            let mut track = self.shared.track.borrow_mut();
            match now {
                DIRECTMANIPULATION_INERTIA => { track.rolls(); false }
                // New fingers stop what still rolls.
                DIRECTMANIPULATION_RUNNING if before == DIRECTMANIPULATION_INERTIA => {
                    let (scale, x, y) = (track.scale, track.x, track.y);
                    track.stopped();
                    (track.scale, track.x, track.y) = (scale, x, y);
                    false
                }
                DIRECTMANIPULATION_READY => track.stopped(),
                _ => false,
            }
        };
        // This makes it run and stop once more, and then it hasn't moved.
        if goes_back && let Some(view) = view.as_ref() { unsafe { let _ = view.ZoomToRect(0.0, 0.0, SIDE as f32, SIDE as f32, false); } }
        self.shared.wake();
        Ok(())
    }

    fn OnViewportUpdated(&self, _: Ref<IDirectManipulationViewport>) -> Result<()> { Ok(()) }

    fn OnContentUpdated(&self, _: Ref<IDirectManipulationViewport>, content: Ref<IDirectManipulationContent>) -> Result<()> {
        // Scale, turn and way: [scale, 0, 0, scale, x, y].
        let mut way = [0.0_f32; 6];
        unsafe { content.as_ref().ok_or(E_POINTER)?.GetContentTransform(&mut way)? };
        self.shared.track.borrow_mut().moved(way[0], way[4], way[5]);
        Ok(())
    }
}

impl IDirectManipulationInteractionEventHandler_Impl for Listener_Impl {
    fn OnInteraction(&self, _: Ref<IDirectManipulationViewport2>, what: DIRECTMANIPULATION_INTERACTION_TYPE) -> Result<()> {
        match what {
            DIRECTMANIPULATION_INTERACTION_BEGIN => self.shared.touches.set(true),
            DIRECTMANIPULATION_INTERACTION_END => self.shared.touches.set(false),
            _ => return Ok(()),
        }
        self.shared.wake();
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use WheelPhase::*;

    fn told(track: &mut Track) -> Vec<(WheelPhase, f32)> {
        track.did.drain(..).map(|did| match did { Did::Scroll { dy, phase, .. } => (phase, dy), Did::Pinch(by) => (Notch, by) }).collect()
    }

    #[test]
    fn fingers_move_let_go_and_it_rolls() {
        let mut track = Track::default();
        track.moved(1.0, 0.0, 5.0);
        track.moved(1.0, 0.0, 12.0);
        track.moved(1.0, 0.0, 12.0);
        track.rolls();
        track.moved(1.0, 0.0, 20.0);
        assert!(track.stopped());
        assert_eq!(told(&mut track), [(Began, 5.0), (Moved, 7.0), (Ended, 0.0), (Rolling, 8.0), (Rolling, 0.0)]);
        // The way back says nothing.
        assert!(!track.stopped());
        assert!(track.did.is_empty());
    }

    #[test]
    fn fingers_that_stop_first_dont_roll() {
        let mut track = Track::default();
        track.moved(1.0, 3.0, 0.0);
        track.stopped();
        assert_eq!(told(&mut track), [(Began, 0.0), (Ended, 0.0)]);
    }

    #[test]
    fn a_pinch_may_begin_with_a_little_way() {
        let mut track = Track::default();
        track.moved(1.0, 0.0, 2.0);
        track.moved(1.5, 0.0, 4.0);
        track.moved(3.0, 9.0, 9.0);
        track.stopped();
        assert_eq!(told(&mut track), [(Began, 2.0), (Ended, 0.0), (Notch, 1.5), (Notch, 2.0)]);
    }
}
