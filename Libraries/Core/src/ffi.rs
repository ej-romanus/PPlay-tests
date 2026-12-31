//! The C interface in `include/pplay_core.h`, which documents it.

use std::ffi::{c_char, c_void, CStr, OsStr};
use std::os::unix::ffi::OsStrExt;
use std::path::Path;
use std::time::Duration;

use serde::Serialize;

use crate::core::{Core, Listener};
use crate::net::{Request, Response};
use crate::notice::Notice;
use crate::view::View;

/// Lent for the length of a call.
#[repr(C)]
#[derive(Clone, Copy)]
pub struct Text {
    data: *const u8,
    length: usize,
}

impl Text {
    fn lend(bytes: &[u8]) -> Self {
        Text { data: bytes.as_ptr(), length: bytes.len() }
    }

    unsafe fn read<'a>(self) -> &'a [u8] {
        match self.data.is_null() {
            true => &[],
            false => std::slice::from_raw_parts(self.data, self.length),
        }
    }
}

/// Given away. Comes back through `pplay_core_free`.
#[repr(C)]
pub struct Bytes {
    data: *mut u8,
    length: usize,
}

impl Bytes {
    fn none() -> Self {
        Bytes { data: std::ptr::null_mut(), length: 0 }
    }

    fn give(bytes: Vec<u8>) -> Self {
        if bytes.is_empty() {
            return Bytes::none();
        }
        let length = bytes.len();
        let data = Box::into_raw(bytes.into_boxed_slice()).cast();
        Bytes { data, length }
    }

    fn problem(result: Result<(), String>) -> Self {
        match result {
            Ok(()) => Bytes::none(),
            Err(message) => Bytes::give(message.into_bytes()),
        }
    }
}

#[repr(C)]
pub struct Header {
    name: Text,
    value: Text,
}

#[repr(C)]
pub struct Fetch {
    method: Text,
    url: Text,
    headers: *const Header,
    header_count: usize,
    body: Text,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct Callbacks {
    context: *mut c_void,
    changed: extern "C" fn(*mut c_void, u32),
    notice: extern "C" fn(*mut c_void, Text),
    fetch: extern "C" fn(*mut c_void, u64, *const Fetch),
}

// The header asks for a context that any thread may use.
unsafe impl Send for Callbacks {}
unsafe impl Sync for Callbacks {}

impl Listener for Callbacks {
    fn changed(&self, views: u32) {
        (self.changed)(self.context, views);
    }

    fn notice(&self, notice: &Notice) {
        (self.notice)(self.context, Text::lend(&json(notice)));
    }

    fn fetch(&self, id: u64, request: &Request) {
        let headers: Vec<Header> = request
            .headers
            .iter()
            .map(|(name, value)| Header {
                name: Text::lend(name.as_bytes()),
                value: Text::lend(value.as_bytes()),
            })
            .collect();
        let fetch = Fetch {
            method: Text::lend(request.method.as_bytes()),
            url: Text::lend(request.url.as_bytes()),
            headers: headers.as_ptr(),
            header_count: headers.len(),
            body: Text::lend(&request.body),
        };
        (self.fetch)(self.context, id, &fetch);
    }
}

fn json(value: &impl Serialize) -> Vec<u8> {
    serde_json::to_vec(value).unwrap_or_default()
}

const STOPPED: &str = "The core is stopped";

/// # Safety
/// `folder` ends in a zero, `key` is readable for its length, and `callbacks` stay valid until
/// `pplay_core_stop` returns.
#[no_mangle]
pub unsafe extern "C" fn pplay_core_start(
    folder: *const c_char,
    key: Text,
    callbacks: Callbacks,
) -> Bytes {
    let folder = Path::new(OsStr::from_bytes(CStr::from_ptr(folder).to_bytes()));
    let key = match key.read() {
        [] => Ok(None),
        key => key.try_into().map(Some).map_err(|_| "The key has another length".to_owned()),
    };
    Bytes::problem(key.and_then(|key| Core::start(folder, key, Box::new(callbacks))).map(|_| ()))
}

/// # Safety
/// `command` is readable for its length.
#[no_mangle]
pub unsafe extern "C" fn pplay_core_send(command: Text) -> Bytes {
    let command = serde_json::from_slice(command.read()).map_err(|error| error.to_string());
    Bytes::problem(command.and_then(|command| match Core::running() {
        Some(core) => core.send(command),
        None => Err(STOPPED.to_owned()),
    }))
}

#[no_mangle]
pub extern "C" fn pplay_core_view(view: u32) -> Bytes {
    match (Core::running(), View::from_number(view)) {
        (Some(core), Some(view)) => Bytes::give(core.view(view)),
        _ => Bytes::none(),
    }
}

/// # Safety
/// `body` and `problem` are readable for their lengths.
#[no_mangle]
pub unsafe extern "C" fn pplay_core_fetched(id: u64, status: u16, body: Text, problem: Text) {
    let Some(core) = Core::running() else { return };
    let problem = problem.read();
    core.answer(
        id,
        match problem.is_empty() {
            true => Ok(Response { status, body: body.read().to_vec() }),
            false => Err(String::from_utf8_lossy(problem).into_owned()),
        },
    );
}

#[no_mangle]
pub extern "C" fn pplay_core_settle(milliseconds: u32) -> bool {
    let limit = Duration::from_millis(milliseconds.into());
    Core::running().is_none_or(|core| core.settle(limit))
}

#[no_mangle]
pub extern "C" fn pplay_core_stop() {
    Core::stop(Duration::from_secs(5));
}

/// # Safety
/// `bytes` came from this library and is freed once.
#[no_mangle]
pub unsafe extern "C" fn pplay_core_free(bytes: Bytes) {
    if !bytes.data.is_null() {
        drop(Box::from_raw(std::ptr::slice_from_raw_parts_mut(bytes.data, bytes.length)));
    }
}
