//! What the viewer has set for all apps, the displays, and what the computer is doing. It is read once and again when Windows says that
//! something changed, which comes in bursts, so each look waits a moment for the rest of them.

use std::cell::{Cell, OnceCell, RefCell};
use std::rc::Rc;
use std::time::Duration;

use pplay_base::{TaskSlot, exec};
use pplay_draw::size;
use windows::Win32::Devices::Display::*;
use windows::Win32::Foundation::{ERROR_SUCCESS, HANDLE, HWND, LPARAM, WPARAM};
use windows::Win32::Globalization::{GetLocaleInfoEx, GetUserDefaultLocaleName, GetUserPreferredUILanguages, LOCALE_STIMEFORMAT, MUI_LANGUAGE_NAME};
use windows::Win32::Graphics::Dxgi::Common::DXGI_COLOR_SPACE_RGB_FULL_G2084_NONE_P2020;
use windows::Win32::Graphics::Dxgi::{CreateDXGIFactory1, IDXGIFactory1, IDXGIOutput6};
use windows::Win32::Graphics::Gdi::{DEVMODEW, ENUM_CURRENT_SETTINGS, EnumDisplaySettingsW, GetMonitorInfoW, HMONITOR, MONITORINFOEXW};
use windows::Win32::System::Power::*;
use windows::Win32::System::Registry::*;
use windows::Win32::System::RemoteDesktop::{
    NOTIFY_FOR_THIS_SESSION, WTS_CURRENT_SESSION, WTS_SESSIONSTATE_LOCK, WTSFreeMemory, WTSINFOEXW, WTSQuerySessionInformationW, WTSRegisterSessionNotification, WTSSessionInfoEx,
};
use windows::Win32::System::SystemServices::{GUID_ACDC_POWER_SOURCE, GUID_BATTERY_PERCENTAGE_REMAINING, GUID_CONSOLE_DISPLAY_STATE, GUID_POWER_SAVING_STATUS};
use windows::Win32::System::Threading::*;
use windows::Win32::System::WinRT::IInputPaneInterop;
use windows::Win32::UI::Accessibility::{HCF_HIGHCONTRASTON, HIGHCONTRASTW};
use windows::Win32::UI::Input::KeyboardAndMouse::GetDoubleClickTime;
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::UI::ViewManagement::InputPane;
use windows::core::{BOOL, GUID, Interface, PCWSTR, PWSTR, factory, w};

use super::{Office, frame, hidden, office, wide, words};
use crate::{Awake, Display, Event, System};

/// Energy saver, as Windows 11 has it since 24H2, also without a battery. The windows crate doesn't know it yet.
const GUID_ENERGY_SAVER_STATUS: GUID = GUID::from_u128(0x550e8400_e29b_41d4_a716_446655440000);

#[derive(Default)]
pub(crate) struct State {
    system: OnceCell<RefCell<Rc<System>>>,
    /// Lines for a notch, and letters for one to the side.
    wheel: Cell<Option<(u32, u32)>>,
    displays: RefCell<Vec<(isize, Display)>>,
    looks: TaskSlot,
    looks_at_displays: TaskSlot,
}

/// Somebody has to sign in again before they see anything. Windows only tells when this changes.
pub(super) fn is_locked() -> bool {
    let (mut told, mut bytes) = (windows::core::PWSTR::null(), 0);
    // SAFETY: Windows gives one of these for this question, and it is let go of again.
    unsafe {
        if WTSQuerySessionInformationW(None, WTS_CURRENT_SESSION, WTSSessionInfoEx, &mut told, &mut bytes).is_err() || told.is_null() { return false }
        let info = told.0.cast::<WTSINFOEXW>().read_unaligned();
        WTSFreeMemory(told.0.cast());
        bytes as usize >= size_of::<WTSINFOEXW>() && info.Level == 1 && info.Data.WTSInfoExLevel1.SessionFlags == WTS_SESSIONSTATE_LOCK as i32
    }
}

impl State {
    pub(super) fn begin(&self, office: &Office) {
        for what in [GUID_ACDC_POWER_SOURCE, GUID_BATTERY_PERCENTAGE_REMAINING, GUID_CONSOLE_DISPLAY_STATE, GUID_POWER_SAVING_STATUS,
            GUID_ENERGY_SAVER_STATUS] {
            unsafe { let _ = RegisterPowerSettingNotification(HANDLE(office.hwnd.0), &what, DEVICE_NOTIFY_WINDOW_HANDLE); }
        }
        unsafe {
            let _ = RegisterSuspendResumeNotification(HANDLE(office.hwnd.0), DEVICE_NOTIFY_WINDOW_HANDLE);
            let _ = WTSRegisterSessionNotification(office.hwnd, NOTIFY_FOR_THIS_SESSION);
        }
        office.cover.begin();
        self.look_at_displays(Duration::ZERO);
    }

    pub(super) fn now(&self) -> Rc<System> { self.system.get_or_init(|| RefCell::new(Rc::new(read()))).borrow().clone() }

    pub(super) fn wheel(&self) -> (u32, u32) {
        if let Some(wheel) = self.wheel.get() { return wheel }
        let (mut lines, mut letters) = (3_u32, 3_u32);
        ask(SPI_GETWHEELSCROLLLINES, 0, &mut lines);
        ask(SPI_GETWHEELSCROLLCHARS, 0, &mut letters);
        self.wheel.set(Some((lines, letters)));
        (lines, letters)
    }

    pub(super) fn handle(&self, office: &Office, message: u32, wide: WPARAM, long: LPARAM) -> Option<isize> {
        match message {
            WM_SETTINGCHANGE | WM_THEMECHANGED | WM_SYSCOLORCHANGE => { self.wheel.set(None); self.look(); None }
            WM_DISPLAYCHANGE => { self.look_at_displays(Duration::from_millis(150)); None }
            WM_WTSSESSION_CHANGE => {
                if let WTS_SESSION_LOCK | WTS_SESSION_UNLOCK = wide.0 as u32 {
                    for window in office.list() { window.hide_for(hidden::LOCKED, wide.0 as u32 == WTS_SESSION_LOCK) }
                }
                None
            }
            WM_POWERBROADCAST => {
                match wide.0 as u32 {
                    PBT_APMSUSPEND => office.tell_all(|| Event::Sleeping(true)),
                    // The other word for it only comes when someone is there, and after this one.
                    PBT_APMRESUMEAUTOMATIC => office.tell_all(|| Event::Sleeping(false)),
                    PBT_APMPOWERSTATUSCHANGE => self.look(),
                    PBT_POWERSETTINGCHANGE => {
                        // SAFETY: with this message, Windows gives one of these, and its data is at least four bytes long for all that were asked for.
                        let (what, value) = unsafe {
                            let setting = long.0 as *const POWERBROADCAST_SETTING;
                            ((*setting).PowerSetting, (&raw const (*setting).Data).cast::<u32>().read_unaligned())
                        };
                        if what == GUID_CONSOLE_DISPLAY_STATE { for window in office.list() { window.hide_for(hidden::DARK, value == 0) } } else { self.look() }
                    }
                    _ => {}
                }
                Some(1)
            }
            _ => None,
        }
    }

    /// PPlay came back to the front. HDR's brightness has no message of its own.
    pub(super) fn look_again(&self) { self.look(); self.look_at_displays(Duration::from_millis(300)) }

    fn look(&self) {
        self.looks.start(async {
            exec::millis(100).await;
            let now = Rc::new(exec::blocking(read).await);
            let office = office();
            if *office.state.now() == *now { return }
            if let Some(system) = office.state.system.get() { *system.borrow_mut() = now }
            office.tell_all(|| Event::System);
        });
    }

    fn look_at_displays(&self, after: Duration) {
        self.looks_at_displays.start(async move {
            exec::sleep(after).await;
            // Asking the graphics driver takes some milliseconds.
            let displays = exec::blocking(|| read_displays(&frame::monitors().into_iter().map(|monitor| monitor.0 as isize).collect::<Vec<_>>())).await;
            let office = office();
            if *office.state.displays.borrow() == displays { return }
            *office.state.displays.borrow_mut() = displays;
            for window in office.list() { window.0.period.set(office.state.period(window.0.monitor.get())) }
            office.tell_all(|| Event::Displays);
        });
    }

    pub(super) fn display(&self, monitor: HMONITOR) -> Display {
        let number = monitor.0 as isize;
        self.displays.borrow().iter().find(|(other, _)| *other == number).map(|(_, display)| display.clone()).unwrap_or_else(|| quick(number).0)
    }

    /// How long a picture stays on this display.
    pub(super) fn period(&self, monitor: HMONITOR) -> Duration { Duration::from_secs_f64(1.0 / self.display(monitor).hertz.clamp(20.0, 1000.0)) }
}

pub fn system() -> System { (*office().state.now()).clone() }

/// From the window's thread. It lasts until it is set again, or the app ends.
pub fn stay_awake(what: Awake) {
    let state = match what {
        Awake::Nothing => ES_CONTINUOUS, Awake::Computer => ES_CONTINUOUS | ES_SYSTEM_REQUIRED,
        Awake::Screen => ES_CONTINUOUS | ES_SYSTEM_REQUIRED | ES_DISPLAY_REQUIRED
    };
    unsafe { SetThreadExecutionState(state); }
    // Out of sight, Windows would put the app on slow processor cores and make its timers late. A film isn't the work it means.
    let all = PROCESS_POWER_THROTTLING_EXECUTION_SPEED | PROCESS_POWER_THROTTLING_IGNORE_TIMER_RESOLUTION;
    let throttling = PROCESS_POWER_THROTTLING_STATE {
        Version: PROCESS_POWER_THROTTLING_CURRENT_VERSION, ControlMask: if what == Awake::Screen { all } else { 0 }, StateMask: 0
    };
    unsafe { let _ = SetProcessInformation(GetCurrentProcess(), ProcessPowerThrottling, (&raw const throttling).cast(), size_of_val(&throttling) as u32); }
}

/// On a screen to touch, without a keyboard. Windows decides whether it comes.
pub(super) fn show_keyboard(hwnd: HWND) {
    let shown = unsafe { factory::<InputPane, IInputPaneInterop>().and_then(|all| all.GetForWindow::<InputPane>(hwnd)) }.and_then(|pane| pane.TryShow());
    if let Err(error) = shown { log::info!("No keyboard on the screen: {error}") }
}

// MARK: Reading

fn ask<T>(what: SYSTEM_PARAMETERS_INFO_ACTION, size: u32, value: &mut T) -> bool {
    unsafe { SystemParametersInfoW(what, size, Some((&raw mut *value).cast()), SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS(0)) }.is_ok()
}

fn number(key: PCWSTR, name: PCWSTR) -> Option<u32> {
    let (mut value, mut length) = (0_u32, 4_u32);
    let result = unsafe { RegGetValueW(HKEY_CURRENT_USER, key, name, RRF_RT_REG_DWORD, None, Some((&raw mut value).cast()), Some(&mut length)) };
    (result == ERROR_SUCCESS).then_some(value)
}

const PERSONAL: PCWSTR = w!(r"Software\Microsoft\Windows\CurrentVersion\Themes\Personalize");

pub(super) fn taskbar_is_light() -> bool { number(PERSONAL, w!("SystemUsesLightTheme")) == Some(1) }

fn read() -> System {
    let usual = System::default();
    let (mut moves, mut reads) = (BOOL(1), BOOL(0));
    ask(SPI_GETCLIENTAREAANIMATION, 0, &mut moves);
    ask(SPI_GETSCREENREADER, 0, &mut reads);
    let mut contrast = HIGHCONTRASTW { cbSize: size_of::<HIGHCONTRASTW>() as u32, ..Default::default() };
    let high_contrast = ask(SPI_GETHIGHCONTRAST, contrast.cbSize, &mut contrast) && contrast.dwFlags.contains(HCF_HIGHCONTRASTON);
    let mut power = SYSTEM_POWER_STATUS::default();
    let knows_power = unsafe { GetSystemPowerStatus(&mut power) }.is_ok();
    let has_battery = knows_power && power.BatteryFlag != 255 && power.BatteryFlag & 128 == 0;
    let mut region = [0_u16; 85];
    unsafe { GetUserDefaultLocaleName(&mut region); }
    let region = words(&region);
    let mut time = [0_u16; 80];
    unsafe { GetLocaleInfoEx(PCWSTR::null(), LOCALE_STIMEFORMAT, Some(&mut time)); }
    let languages = languages();
    System {
        reduces_motion: !moves.as_bool(),
        reduces_transparency: number(PERSONAL, w!("EnableTransparency")) == Some(0),
        high_contrast,
        is_dark: number(PERSONAL, w!("AppsUseLightTheme")) != Some(1),
        text_scale: number(w!(r"Software\Microsoft\Accessibility"), w!("TextScaleFactor")).map_or(1.0, |percent| (percent as f64 / 100.0).clamp(1.0, 2.25)),
        on_battery: knows_power && power.ACLineStatus == 0,
        battery: (has_battery && power.BatteryLifePercent <= 100).then(|| power.BatteryLifePercent as f64 / 100.0),
        saves_energy: knows_power && power.SystemStatusFlag == 1,
        double_click: unsafe { GetDoubleClickTime() } as f64 / 1000.0,
        languages: if languages.is_empty() { usual.languages } else { languages },
        region: if region.is_empty() { usual.region } else { region },
        uses_24_hours: words(&time).contains('H'),
        reads_aloud: reads.as_bool(),
    }
}

/// The list from the settings. Windows' own language is only the first one of these that it has.
fn languages() -> Vec<String> {
    let split = |list: &[u16]| list.split(|unit| *unit == 0).filter(|word| !word.is_empty()).map(String::from_utf16_lossy).collect::<Vec<_>>();
    let mut list = [0_u16; 2048];
    let mut length = size_of_val(&list) as u32;
    let key = w!(r"Control Panel\International\User Profile");
    let result = unsafe { RegGetValueW(HKEY_CURRENT_USER, key, w!("Languages"), RRF_RT_REG_MULTI_SZ, None, Some(list.as_mut_ptr().cast()), Some(&mut length)) };
    if result == ERROR_SUCCESS { let found = split(&list[..length as usize / 2]); if !found.is_empty() { return found } }
    let (mut count, mut length) = (0, list.len() as u32);
    unsafe {
        if GetUserPreferredUILanguages(MUI_LANGUAGE_NAME, &mut count, Some(PWSTR(list.as_mut_ptr())), &mut length).is_ok() {
            return split(&list[..length as usize])
        }
    }
    vec![]
}

/// What Windows says about a display without asking its driver, and what it calls it.
fn quick(monitor: isize) -> (Display, String) {
    let mut info = MONITORINFOEXW::default();
    info.monitorInfo.cbSize = size_of::<MONITORINFOEXW>() as u32;
    let mut mode = DEVMODEW { dmSize: size_of::<DEVMODEW>() as u16, ..Default::default() };
    let monitor = HMONITOR(monitor as _);
    // SAFETY: the longer of the two kinds begins with the shorter, and its size says which it is.
    let knows = unsafe {
        GetMonitorInfoW(monitor, (&raw mut info).cast()).as_bool()
            && EnumDisplaySettingsW(PCWSTR(info.szDevice.as_ptr()), ENUM_CURRENT_SETTINGS, &mut mode).as_bool()
    };
    let (area, scale, device) = (info.monitorInfo.rcMonitor, frame::scale_of(monitor), words(&info.szDevice));
    // Whole numbers only, where 59 stands for 59.94 and 23 for 23.976. 0 and 1 stand for "as it is".
    let hertz = match mode.dmDisplayFrequency {
        rate if !knows || rate < 2 => 60.0, rate @ (23 | 29 | 47 | 59 | 71 | 119 | 143) => (rate + 1) as f64 * 1000.0 / 1001.0, rate => rate as f64
    };
    let display = Display {
        size: size((area.right - area.left) as f64 / scale, (area.bottom - area.top) as f64 / scale), scale, hertz, is_hdr: false,
        max_full: 250.0, max_part: 250.0, min: 0.2, white: 80.0, name: device.clone(),
    };
    (display, device)
}

fn read_displays(monitors: &[isize]) -> Vec<(isize, Display)> {
    let (paths, modes) = paths();
    let outputs = outputs();
    monitors.iter().map(|&monitor| {
        let (mut display, device) = quick(monitor);
        if let Some(light) = outputs.iter().find(|(other, ..)| *other == monitor) {
            display.is_hdr = light.1;
            // Some say nothing, or nonsense.
            if light.2[0] >= 50.0 {
                let full = if light.2[1] >= 50.0 { light.2[1] } else { light.2[0] };
                (display.max_part, display.max_full, display.min) = (light.2[0] as f64, full as f64, light.2[2] as f64)
            }
        }
        if let Some(path) = paths.iter().find(|path| source(path) == device) {
            // SAFETY: an index in the path belongs to a mode of its kind, which is looked at first.
            let exact = unsafe {
                modes.get(path.targetInfo.Anonymous.modeInfoIdx as usize).filter(|mode| mode.infoType == DISPLAYCONFIG_MODE_INFO_TYPE_TARGET)
                    .map(|mode| mode.Anonymous.targetMode.targetVideoSignalInfo.vSyncFreq)
            }.filter(|rate| rate.Denominator != 0 && rate.Numerator != 0).unwrap_or(path.targetInfo.refreshRate);
            if exact.Denominator != 0 && exact.Numerator / exact.Denominator > 1 { display.hertz = exact.Numerator as f64 / exact.Denominator as f64 }
            let (name, white) = target(path);
            if !name.is_empty() { display.name = name }
            if let (true, Some(white)) = (display.is_hdr, white) { display.white = white }
        }
        (monitor, display)
    }).collect()
}

fn paths() -> (Vec<DISPLAYCONFIG_PATH_INFO>, Vec<DISPLAYCONFIG_MODE_INFO>) {
    // The displays may change between the two questions.
    for _ in 0..3 {
        unsafe {
            let (mut paths, mut modes) = (0, 0);
            if GetDisplayConfigBufferSizes(QDC_ONLY_ACTIVE_PATHS, &mut paths, &mut modes) != ERROR_SUCCESS { break }
            let mut all = (vec![DISPLAYCONFIG_PATH_INFO::default(); paths as usize], vec![DISPLAYCONFIG_MODE_INFO::default(); modes as usize]);
            if QueryDisplayConfig(QDC_ONLY_ACTIVE_PATHS, &mut paths, all.0.as_mut_ptr(), &mut modes, all.1.as_mut_ptr(), None) == ERROR_SUCCESS {
                all.0.truncate(paths as usize);
                all.1.truncate(modes as usize);
                return all
            }
        }
    }
    (vec![], vec![])
}

/// What GDI calls the display of a path, such as `\\.\DISPLAY1`.
fn source(path: &DISPLAYCONFIG_PATH_INFO) -> String {
    let mut name = DISPLAYCONFIG_SOURCE_DEVICE_NAME::default();
    name.header = DISPLAYCONFIG_DEVICE_INFO_HEADER {
        r#type: DISPLAYCONFIG_DEVICE_INFO_GET_SOURCE_NAME, size: size_of_val(&name) as u32, adapterId: path.sourceInfo.adapterId,
        id: path.sourceInfo.id
    };
    if unsafe { DisplayConfigGetDeviceInfo(&mut name.header) } == 0 { words(&name.viewGdiDeviceName) } else { String::new() }
}

/// What people call it, and how bright white is, in nits.
fn target(path: &DISPLAYCONFIG_PATH_INFO) -> (String, Option<f64>) {
    let header = |kind, size: usize| DISPLAYCONFIG_DEVICE_INFO_HEADER {
        r#type: kind, size: size as u32, adapterId: path.targetInfo.adapterId, id: path.targetInfo.id
    };
    let mut name = DISPLAYCONFIG_TARGET_DEVICE_NAME::default();
    name.header = header(DISPLAYCONFIG_DEVICE_INFO_GET_TARGET_NAME, size_of_val(&name));
    let mut white = DISPLAYCONFIG_SDR_WHITE_LEVEL::default();
    white.header = header(DISPLAYCONFIG_DEVICE_INFO_GET_SDR_WHITE_LEVEL, size_of_val(&white));
    unsafe {
        let name = if DisplayConfigGetDeviceInfo(&mut name.header) == 0 { words(&name.monitorFriendlyDeviceName) } else { String::new() };
        let white = (DisplayConfigGetDeviceInfo(&mut white.header) == 0 && white.SDRWhiteLevel > 0).then(|| white.SDRWhiteLevel as f64 / 1000.0 * 80.0);
        (name, white)
    }
}

/// For each display: whether it shows HDR now, and the nits of a small part, of all of it, and of black.
fn outputs() -> Vec<(isize, bool, [f32; 3])> {
    let mut all = vec![];
    unsafe {
        let Ok(factory) = CreateDXGIFactory1::<IDXGIFactory1>() else { return all };
        for adapter in (0..).map_while(|index| factory.EnumAdapters1(index).ok()) {
            for output in (0..).map_while(|index| adapter.EnumOutputs(index).ok()) {
                let Ok(says) = output.cast::<IDXGIOutput6>().and_then(|output| output.GetDesc1()) else { continue };
                all.push((says.Monitor.0 as isize, says.ColorSpace == DXGI_COLOR_SPACE_RGB_FULL_G2084_NONE_P2020,
                    [says.MaxLuminance, says.MaxFullFrameLuminance, says.MinLuminance]));
            }
        }
    }
    all
}

/// Keeps a text in the registry, below the viewer's own part of it. Without a name it is what the key itself says.
pub(super) fn write(key: &str, name: Option<&str>, text: &str) -> bool {
    let (key, name, text) = (wide(key), name.map(wide), wide(text));
    let name = name.as_ref().map_or(PCWSTR::null(), |name| PCWSTR(name.as_ptr()));
    // SAFETY: an HSTRING ends with a zero, which belongs to the text here.
    unsafe { RegSetKeyValueW(HKEY_CURRENT_USER, &key, name, REG_SZ.0, Some(text.as_ptr().cast()), (text.len() as u32 + 1) * 2) == ERROR_SUCCESS }
}
