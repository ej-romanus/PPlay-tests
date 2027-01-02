//! How long the graphics card works on a picture. It is asked for a picture of before, so nobody waits for an answer.

use pplay_d3d::Graphics;
use windows::Win32::Graphics::Direct3D11::*;
use windows::core::{Interface, Result};

use crate::pace::{SECOND, Tick};

struct Watch { whole: ID3D11Query, begins: ID3D11Query, ends: ID3D11Query, is_out: bool }
/// As many as can be on their way at once.
pub struct Meter { all: Vec<Watch>, next: usize, asks: usize, is_open: bool }

impl Meter {
    pub fn new(graphics: &Graphics) -> Result<Meter> {
        let make = |kind| {
            let mut query = None;
            // SAFETY: what comes back goes into a place that lives on.
            unsafe { graphics.device().CreateQuery(&D3D11_QUERY_DESC { Query: kind, MiscFlags: 0 }, Some(&mut query))? };
            query.ok_or_else(windows::core::Error::empty)
        };
        let all = (0..4).map(|_| Ok(Watch { whole: make(D3D11_QUERY_TIMESTAMP_DISJOINT)?, begins: make(D3D11_QUERY_TIMESTAMP)?, ends: make(D3D11_QUERY_TIMESTAMP)?, is_out: false }));
        Ok(Meter { all: all.collect::<Result<_>>()?, next: 0, asks: 0, is_open: false })
    }
    pub fn begin(&mut self, graphics: &Graphics) {
        let watch = &self.all[self.next];
        // All of them are still on their way: this one isn't measured.
        if watch.is_out || self.is_open { return }
        self.is_open = true;
        let _lock = graphics.lock();
        // SAFETY: the context is held, and the queries belong to it.
        unsafe { graphics.context().Begin(&watch.whole); graphics.context().End(&watch.begins) }
    }
    pub fn end(&mut self, graphics: &Graphics) {
        if !std::mem::take(&mut self.is_open) { return }
        let count = self.all.len();
        let watch = &mut self.all[self.next];
        watch.is_out = true;
        self.next = (self.next + 1) % count;
        let _lock = graphics.lock();
        // SAFETY: as above.
        unsafe { graphics.context().End(&watch.ends); graphics.context().End(&watch.whole) }
    }
    /// The oldest that is known by now.
    pub fn take(&mut self, graphics: &Graphics) -> Option<Tick> {
        loop {
            let watch = &self.all[self.asks];
            if !watch.is_out { return None }
            let (mut whole, mut begins, mut ends) = (D3D11_QUERY_DATA_TIMESTAMP_DISJOINT::default(), u64::MAX, u64::MAX);
            let _lock = graphics.lock();
            let ask = |query: &ID3D11Query, to: *mut core::ffi::c_void, size: usize| {
                // SAFETY: the context is held, and the place is as large as the answer. "Not yet" is no error, so the place shows whether there was one.
                let Ok(query) = query.cast::<ID3D11Asynchronous>() else { return };
                let _ = unsafe { graphics.context().GetData(&query, Some(to), size as u32, D3D11_ASYNC_GETDATA_DONOTFLUSH.0 as u32) };
            };
            ask(&watch.whole, (&raw mut whole).cast(), size_of_val(&whole));
            if whole.Frequency == 0 { return None }
            ask(&watch.begins, (&raw mut begins).cast(), 8);
            ask(&watch.ends, (&raw mut ends).cast(), 8);
            self.all[self.asks].is_out = false;
            self.asks = (self.asks + 1) % self.all.len();
            // The card changed its speed meanwhile, or has none to tell.
            if whole.Disjoint.as_bool() || begins == u64::MAX || ends == u64::MAX || ends < begins { continue }
            return Some(((ends - begins) as f64 / whole.Frequency as f64 * SECOND) as Tick)
        }
    }
}
