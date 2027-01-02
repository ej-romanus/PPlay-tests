//! Whether there is a way to the internet, and what it costs: what `NWPathMonitor` says in the Swift app.

use std::cell::Cell;
use std::sync::{LazyLock, Mutex};

use crate::exec::Door;
use crate::signal::{State, is_noted};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Connection {
    pub is_offline: bool,
    /// Mobile data or a phone's hotspot.
    pub is_expensive: bool,
    /// The viewer wants to save data, or little is left.
    pub is_constrained: bool,
}

struct Line {
    now: Connection,
    /// Said by hand counts more than what the system says.
    said: Option<bool>,
    doors: Vec<Door>,
}

static LINE: LazyLock<Mutex<Line>> = LazyLock::new(|| Mutex::new(Line { now: system::begin(), said: None, doors: Vec::new() }));

thread_local! { static SEEN: Cell<Option<State<()>>> = const { Cell::new(None) }; }

fn now(line: &Line) -> Connection { Connection { is_offline: line.said.unwrap_or(line.now.is_offline), ..line.now } }

/// What holds at the moment. Notes the reader, who is told when it changes.
pub fn connection() -> Connection {
    let mut line = LINE.lock().unwrap();
    if is_noted() {
        SEEN.with(|seen| match seen.get() {
            Some(slot) => slot.note(),
            None => { let slot = State::make(()); slot.note(); seen.set(Some(slot)); line.doors.push(Door::new()); }
        });
    }
    now(&line)
}

/// Notes the reader.
pub fn is_offline() -> bool { connection().is_offline }

/// For errors, on the net's own threads.
pub(super) fn is_known_offline() -> bool { now(&LINE.lock().unwrap()).is_offline }

/// Says it by hand, for tests and the demo, until it is `None` again.
pub fn set_offline(is_offline: Option<bool>) { change(|line| line.said = is_offline) }

fn change(change: impl FnOnce(&mut Line)) {
    let mut line = LINE.lock().unwrap();
    let before = now(&line);
    change(&mut line);
    if now(&line) == before { return }
    for door in &line.doors { door.send(|| if let Some(slot) = SEEN.get() { slot.tell() }) }
}

#[cfg(windows)]
mod system {
    use std::ffi::c_void;

    use windows::Win32::Foundation::{HANDLE, NO_ERROR};
    use windows::Win32::NetworkManagement::IpHelper::PNETWORK_CONNECTIVITY_HINT_CHANGE_CALLBACK;
    use windows::Win32::Networking::WinSock::{
        NL_NETWORK_CONNECTIVITY_HINT, NetworkConnectivityCostHintFixed, NetworkConnectivityCostHintVariable, NetworkConnectivityLevelHintHidden,
        NetworkConnectivityLevelHintNone,
    };
    use windows::Win32::System::LibraryLoader::{GetProcAddress, LoadLibraryW};
    use windows::core::{BOOL, s, w};

    use super::Connection;

    type Notify =
        unsafe extern "system" fn(PNETWORK_CONNECTIVITY_HINT_CHANGE_CALLBACK, *const c_void, BOOL, *mut HANDLE) -> windows::Win32::Foundation::WIN32_ERROR;
    type Get = unsafe extern "system" fn(*mut NL_NETWORK_CONNECTIVITY_HINT) -> windows::Win32::Foundation::WIN32_ERROR;

    /// Windows calls `changed` from now on. Before version 2004 of Windows 10 it can't, and there every request finds out by itself.
    pub fn begin() -> Connection {
        // SAFETY: both functions are looked up by their names and have these types in Windows' headers. The callback is a plain function that stays, and
        // the hint is ours to write to.
        unsafe {
            let Ok(library) = LoadLibraryW(w!("iphlpapi.dll")) else { return Connection::default() };
            let (Some(get), Some(notify)) =
                (GetProcAddress(library, s!("GetNetworkConnectivityHint")), GetProcAddress(library, s!("NotifyNetworkConnectivityHintChange")))
            else {
                return Connection::default();
            };
            let (get, notify) = (
                std::mem::transmute::<unsafe extern "system" fn() -> isize, Get>(get),
                std::mem::transmute::<unsafe extern "system" fn() -> isize, Notify>(notify),
            );
            let mut hint = NL_NETWORK_CONNECTIVITY_HINT::default();
            let now = if get(&mut hint) == NO_ERROR { read(&hint) } else { Connection::default() };
            let mut handle = HANDLE::default();
            if notify(Some(changed), std::ptr::null(), false.into(), &mut handle) != NO_ERROR { log::warn!("Windows doesn't say when the network changes") }
            now
        }
    }

    unsafe extern "system" fn changed(_: *const c_void, hint: NL_NETWORK_CONNECTIVITY_HINT) { let now = read(&hint); super::change(|line| line.now = now) }

    fn read(hint: &NL_NETWORK_CONNECTIVITY_HINT) -> Connection {
        // A network without the internet can still have a server of the viewer's own.
        Connection { is_offline: [NetworkConnectivityLevelHintNone, NetworkConnectivityLevelHintHidden].contains(&hint.ConnectivityLevel),
                     is_expensive: [NetworkConnectivityCostHintFixed, NetworkConnectivityCostHintVariable].contains(&hint.ConnectivityCost) || hint.Roaming,
                     is_constrained: hint.ApproachingDataLimit || hint.OverDataLimit }
    }
}

#[cfg(not(windows))]
mod system {
    /// Here nobody says it, and every request finds out by itself.
    pub fn begin() -> super::Connection { super::Connection::default() }
}
