//! What goes to and comes from other apps: the clipboard, files that are dropped, dialogs, links, and later copies of PPlay.

use std::cell::{Cell, RefCell};
use std::future::Future;
use std::path::{Path, PathBuf};
use std::sync::OnceLock;

use pplay_base::exec;
use windows::ApplicationModel::DataTransfer::{DataRequestedEventArgs, DataTransferManager};
use windows::Foundation::{TypedEventHandler, Uri};
use windows::Win32::Foundation::*;
use windows::Win32::System::Com::*;
use windows::Win32::System::DataExchange::*;
use windows::Win32::System::Memory::{GMEM_MOVEABLE, GlobalAlloc, GlobalLock, GlobalSize, GlobalUnlock};
use windows::Win32::System::Ole::*;
use windows::Win32::System::Registry::{HKEY_CURRENT_USER, RegDeleteKeyValueW, RegDeleteTreeW};
use windows::Win32::System::SystemServices::MODIFIERKEYS_FLAGS;
use windows::Win32::System::Threading::{CreateMutexW, Sleep};
use windows::Win32::UI::Controls::Dialogs::{CC_ANYCOLOR, CC_FULLOPEN, CC_RGBINIT, CHOOSECOLORW, ChooseColorW};
use windows::Win32::UI::Shell::Common::COMDLG_FILTERSPEC;
use windows::Win32::UI::Shell::*;
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::core::{HSTRING, PCWSTR, PWSTR, Ref, Result, implement, w};

use super::{Office, Window, office, system::write, wide};
use crate::{Event, FileWish, Opens};

// MARK: One copy

static NAME: OnceLock<String> = OnceLock::new();

pub(super) fn name() -> &'static str { NAME.get().map_or("PPlay", String::as_str) }
pub(super) fn class_name() -> String { format!("{} office", name()) }
/// What Windows calls PPlay by where it isn't a file: for messages, and for the taskbar.
pub(super) fn app_id() -> String { format!("{0}.{0}", name()) }

/// Marks a message from another copy.
const LINKS: usize = 0x5050_6c61;

/// Before [`run`](crate::run): whether this is the only copy of `name` that runs for this viewer. If not, the other one gets the links and files, and comes to
/// the front. Then this one has nothing left to do.
pub fn claim(name: &str, links: &[String]) -> bool {
    let _ = NAME.set(name.into());
    unsafe {
        let _ = SetCurrentProcessExplicitAppUserModelID(&wide(&app_id()));
        // Windows lets go of it when the process ends, however it does.
        let Ok(mutex) = CreateMutexW(None, false, &wide(&format!("Local\\{name}"))) else { return true };
        if GetLastError() != ERROR_ALREADY_EXISTS { return true }
        let _ = CloseHandle(mutex);
        // Files are named from where this copy was started, which the other one doesn't know.
        let whole = links.iter().map(|link| if link.contains("://") || link.starts_with("magnet:") { link.clone() } else {
            std::path::absolute(link).ok().filter(|path| path.exists()).map_or_else(|| link.clone(), |path| path.to_string_lossy().into_owned())
        });
        let text: Vec<u16> = whole.collect::<Vec<_>>().join("\n").encode_utf16().collect();
        let class = wide(&class_name());
        // The other one may be about to start, or to end.
        for _ in 0..100 {
            if let Ok(other) = FindWindowW(&class, PCWSTR::null()) {
                let mut process = 0;
                GetWindowThreadProcessId(other, Some(&mut process));
                // The viewer started this one, so only this one may bring a window to the front, or let another do it.
                let _ = AllowSetForegroundWindow(process);
                let data = COPYDATASTRUCT { dwData: LINKS, cbData: text.len() as u32 * 2, lpData: text.as_ptr() as *mut _ };
                let mut answer = 0;
                SendMessageTimeoutW(other, WM_COPYDATA, WPARAM(0), LPARAM(&raw const data as isize), SMTO_ABORTIFHUNG, 5000, Some(&mut answer));
                if answer == 1 { return false }
            }
            Sleep(50);
        }
        log::warn!("Another copy runs but doesn't answer");
        false
    }
}

/// Another copy of PPlay has something.
pub(super) fn heard(office: &Office, long: LPARAM) -> Option<isize> {
    // SAFETY: with this message, Windows gives a copy of what was sent, which lives as long as the message does.
    let text = unsafe {
        let data = (long.0 as *const COPYDATASTRUCT).as_ref()?;
        if data.dwData != LINKS { return None }
        if data.cbData == 0 || data.lpData.is_null() { String::new() } else {
            String::from_utf16_lossy(std::slice::from_raw_parts(data.lpData.cast::<u16>(), data.cbData as usize / 2))
        }
    };
    let window = office.first()?;
    // The other copy waits for the answer, so this comes after it.
    exec::soon(move || {
        window.bring_to_front();
        for link in text.split('\n') { window.tell(Event::Open(link.into())); }
    });
    Some(1)
}

// MARK: Clipboard

struct Clipboard;

impl Clipboard {
    fn open() -> Option<Clipboard> {
        // Another app may have it open for a moment.
        for _ in 0..10 { if unsafe { OpenClipboard(Some(office().hwnd)) }.is_ok() { return Some(Clipboard) } unsafe { Sleep(1) } }
        None
    }

    fn put(&self, kind: u32, bytes: &[u8]) {
        unsafe {
            let Ok(memory) = GlobalAlloc(GMEM_MOVEABLE, bytes.len().max(1)) else { return };
            let place = GlobalLock(memory).cast::<u8>();
            if place.is_null() { let _ = GlobalFree(Some(memory)); return }
            // SAFETY: as many bytes were just asked for.
            place.copy_from_nonoverlapping(bytes.as_ptr(), bytes.len());
            let _ = GlobalUnlock(memory);
            // It belongs to Windows now, if it took it.
            if SetClipboardData(kind, Some(HANDLE(memory.0))).is_err() { let _ = GlobalFree(Some(memory)); }
        }
    }
}

impl Drop for Clipboard { fn drop(&mut self) { unsafe { let _ = CloseClipboard(); } } }

fn put_text(text: &str) -> Option<Clipboard> {
    let clipboard = Clipboard::open()?;
    unsafe { EmptyClipboard() }.ok()?;
    let units: Vec<u8> = text.encode_utf16().chain([0]).flat_map(u16::to_ne_bytes).collect();
    clipboard.put(CF_UNICODETEXT.0 as u32, &units);
    Some(clipboard)
}

pub fn copy(text: &str) { put_text(text); }

/// For what can hold a key: it stays on this computer, and apps that keep what was copied leave it alone.
pub fn copy_privately(text: &str) {
    let Some(clipboard) = put_text(text) else { return };
    for name in [w!("ExcludeClipboardContentFromMonitorProcessing"), w!("CanIncludeInClipboardHistory"), w!("CanUploadToCloudClipboard")] {
        clipboard.put(unsafe { RegisterClipboardFormatW(name) }, &0_u32.to_ne_bytes());
    }
}

/// The text that was copied last, here or in another app.
pub fn pasted() -> Option<String> {
    let _clipboard = Clipboard::open()?;
    // SAFETY: the memory belongs to the clipboard, which stays open until the text is read.
    unsafe { read_text(HGLOBAL(GetClipboardData(CF_UNICODETEXT.0 as u32).ok()?.0)) }
}

unsafe fn read_text(memory: HGLOBAL) -> Option<String> {
    unsafe {
        let units = GlobalLock(memory).cast::<u16>();
        if units.is_null() { return None }
        // SAFETY: it may lack the zero at its end, but not be longer than it says.
        let text = super::words(std::slice::from_raw_parts(units, GlobalSize(memory) / 2));
        let _ = GlobalUnlock(memory);
        Some(text)
    }
}

// MARK: Dropping

/// Takes files and links from other apps.
#[implement(IDropTarget)]
struct Target { window: isize, over: RefCell<Option<Dropped>>, at: Cell<Option<(i32, i32)>>, is_wanted: Cell<bool>, helper: Option<IDropTargetHelper> }

#[derive(Clone, Default)]
struct Dropped { paths: Vec<PathBuf>, link: Option<String> }

pub(super) fn take_files(window: &Window) {
    // It draws what is held, as Explorer does.
    let helper = unsafe { CoCreateInstance(&CLSID_DragDropHelper, None, CLSCTX_INPROC_SERVER) }.ok();
    let target: IDropTarget = Target { window: window.handle(), over: RefCell::default(), at: Cell::default(), is_wanted: Cell::new(false), helper }.into();
    if let Err(error) = unsafe { RegisterDragDrop(window.hwnd(), &target) } { log::warn!("Nothing can be dropped: {error}") }
}

pub(super) fn leave_files(window: &Window) { unsafe { let _ = RevokeDragDrop(window.hwnd()); } }

fn held(data: &IDataObject) -> Dropped {
    let get = |kind: u16| {
        let format = FORMATETC { cfFormat: kind, ptd: std::ptr::null_mut(), dwAspect: DVASPECT_CONTENT.0, lindex: -1, tymed: TYMED_HGLOBAL.0 as u32 };
        unsafe { data.GetData(&format) }.ok()
    };
    let mut dropped = Dropped::default();
    unsafe {
        if let Some(mut medium) = get(CF_HDROP.0) {
            // SAFETY: memory was asked for, so memory it is.
            let files = HDROP(medium.u.hGlobal.0);
            for index in 0..DragQueryFileW(files, u32::MAX, None) {
                let mut name = vec![0_u16; DragQueryFileW(files, index, None) as usize + 1];
                DragQueryFileW(files, index, Some(&mut name));
                name.pop();
                dropped.paths.push(path_of(&name));
            }
            ReleaseStgMedium(&mut medium);
        }
        if dropped.paths.is_empty() {
            for kind in [RegisterClipboardFormatW(w!("UniformResourceLocatorW")) as u16, CF_UNICODETEXT.0] {
                let Some(mut medium) = get(kind) else { continue };
                let text = read_text(medium.u.hGlobal);
                ReleaseStgMedium(&mut medium);
                let link = text.and_then(|text| text.lines().next().map(|line| line.trim().to_string()))
                    .filter(|line| line.contains("://") || line.starts_with("magnet:"));
                if link.is_some() { dropped.link = link; break }
            }
        }
    }
    dropped
}

impl Target {
    fn over(&self, at: &POINTL) -> bool {
        // Windows asks all the time, also while the pointer stands still.
        if self.at.replace(Some((at.x, at.y))) == Some((at.x, at.y)) { return self.is_wanted.get() }
        let Some(window) = office().list().into_iter().find(|window| window.handle() == self.window) else { return false };
        let Some(dropped) = self.over.borrow().clone() else { return false };
        if dropped.paths.is_empty() && dropped.link.is_none() { return false }
        let used = window.tell(Event::FilesOver { at: window.point_on_screen(at.x, at.y), paths: dropped.paths });
        self.is_wanted.set(used);
        used
    }
    fn effect(&self, is_wanted: bool) -> DROPEFFECT {
        if !is_wanted { DROPEFFECT_NONE } else if self.over.borrow().as_ref().is_some_and(|over| over.link.is_some()) { DROPEFFECT_LINK }
        else { DROPEFFECT_COPY }
    }
}

impl IDropTarget_Impl for Target_Impl {
    fn DragEnter(&self, data: Ref<IDataObject>, _: MODIFIERKEYS_FLAGS, at: &POINTL, effect: *mut DROPEFFECT) -> Result<()> {
        *self.over.borrow_mut() = Some(held(data.ok()?));
        self.at.set(None);
        let now = self.effect(self.over(at));
        unsafe {
            *effect = now;
            if let Some(helper) = &self.helper { let _ = helper.DragEnter(HWND(self.window as _), data.ok()?, &POINT { x: at.x, y: at.y }, now); }
        }
        Ok(())
    }

    fn DragOver(&self, _: MODIFIERKEYS_FLAGS, at: &POINTL, effect: *mut DROPEFFECT) -> Result<()> {
        let now = self.effect(self.over(at));
        unsafe { *effect = now; if let Some(helper) = &self.helper { let _ = helper.DragOver(&POINT { x: at.x, y: at.y }, now); } }
        Ok(())
    }

    fn DragLeave(&self) -> Result<()> {
        if let Some(helper) = &self.helper { unsafe { let _ = helper.DragLeave(); } }
        self.over.take();
        if let Some(window) = office().list().into_iter().find(|window| window.handle() == self.window) { window.tell(Event::FilesGone); }
        Ok(())
    }

    fn Drop(&self, data: Ref<IDataObject>, _: MODIFIERKEYS_FLAGS, at: &POINTL, effect: *mut DROPEFFECT) -> Result<()> {
        let now = self.effect(self.over(at));
        unsafe { *effect = now; if let Some(helper) = &self.helper { let _ = helper.Drop(data.ok()?, &POINT { x: at.x, y: at.y }, now); } }
        let Some(dropped) = self.over.take() else { return Ok(()) };
        let Some(window) = office().list().into_iter().find(|window| window.handle() == self.window) else { return Ok(()) };
        if now == DROPEFFECT_NONE { window.tell(Event::FilesGone); return Ok(()) }
        let at = window.point_on_screen(at.x, at.y);
        // The app that it came from waits until this is over.
        exec::soon(move || match dropped.link {
            Some(link) => { window.tell(Event::FilesGone); window.tell(Event::Open(link)); }
            None => { window.tell(Event::FilesDropped { at, paths: dropped.paths }); }
        });
        Ok(())
    }
}

// MARK: Asking Windows' shell

/// Runs something on a thread of its own, as the shell wants it. It can take seconds, when a folder is on another computer. It begins at once.
fn aside<T: Send + 'static>(work: impl FnOnce() -> T + Send + 'static) -> impl Future<Output = Option<T>> + 'static {
    let (sender, mut receiver) = exec::channel();
    let started = std::thread::Builder::new().name("shell".into()).spawn(move || unsafe {
        let is_ready = CoInitializeEx(None, COINIT_APARTMENTTHREADED | COINIT_DISABLE_OLE1DDE).is_ok();
        sender.send(work());
        if is_ready { CoUninitialize() }
    });
    if let Err(error) = started { log::error!("No thread for the shell: {error}") }
    async move { receiver.next().await }
}

fn take(text: PWSTR) -> Option<PathBuf> {
    // SAFETY: the shell gave it, ended by a zero, to be freed here.
    unsafe { let path = (!text.is_null()).then(|| path_of(text.as_wide())); CoTaskMemFree(Some(text.0.cast())); path }
}

/// Names of files can have things in them that aren't letters, and must be found again.
fn path_of(units: &[u16]) -> PathBuf { <std::ffi::OsString as std::os::windows::ffi::OsStringExt>::from_wide(units).into() }

fn ask(owner: isize, wish: FileWish, saves: bool) -> Result<Vec<PathBuf>> {
    unsafe {
        let dialog: IFileDialog = if saves {
            CoCreateInstance(&FileSaveDialog, None, CLSCTX_INPROC_SERVER)?
        } else { CoCreateInstance(&FileOpenDialog, None, CLSCTX_INPROC_SERVER)? };
        let mut options = dialog.GetOptions()? | FOS_FORCEFILESYSTEM | FOS_NOCHANGEDIR;
        if wish.folders { options |= FOS_PICKFOLDERS } else if !saves { options |= FOS_FILEMUSTEXIST }
        if wish.many { options |= FOS_ALLOWMULTISELECT }
        dialog.SetOptions(options)?;
        if !wish.title.is_empty() { dialog.SetTitle(&wide(&wish.title))? }
        if let Some(name) = &wish.name { dialog.SetFileName(&wide(name))? }
        let kinds: Vec<(HSTRING, HSTRING)> = wish.kinds.iter()
            .map(|(name, endings)| (wide(name), wide(&if endings.is_empty() { "*.*".into() }
                else { endings.iter().map(|ending| format!("*.{ending}")).collect::<Vec<_>>().join(";") }))).collect();
        if !kinds.is_empty() && !wish.folders {
            dialog.SetFileTypes(&kinds.iter().map(|(name, endings)| COMDLG_FILTERSPEC {
                pszName: PCWSTR(name.as_ptr()), pszSpec: PCWSTR(endings.as_ptr())
            }).collect::<Vec<_>>())?;
            if let (true, Some(ending)) = (saves, wish.kinds[0].1.first()) { dialog.SetDefaultExtension(&wide(ending))? }
        }
        dialog.Show(Some(HWND(owner as _)))?;
        let path = |item: IShellItem| item.GetDisplayName(SIGDN_FILESYSPATH).ok().and_then(take);
        if saves || !wish.many { return Ok(path(dialog.GetResult()?).into_iter().collect()) }
        let items = windows::core::Interface::cast::<IFileOpenDialog>(&dialog)?.GetResults()?;
        Ok((0..items.GetCount()?).filter_map(|index| items.GetItemAt(index).ok().and_then(path)).collect())
    }
}

/// Nothing when the viewer cancels.
pub fn ask_for_files(window: &Window, wish: FileWish) -> impl Future<Output = Vec<PathBuf>> + 'static {
    let owner = window.handle();
    let answer = aside(move || ask(owner, wish, false));
    async move { found(answer.await) }
}

pub fn ask_where_to_save(window: &Window, wish: FileWish) -> impl Future<Output = Option<PathBuf>> + 'static {
    let owner = window.handle();
    let answer = aside(move || ask(owner, FileWish { many: false, folders: false, ..wish }, true));
    async move { found(answer.await).into_iter().next() }
}

/// Any colour, in Windows' own window for that. Nothing when the viewer cancels.
/// - `start`: the one it begins with, and the answer: six digits.
pub fn ask_for_colour(window: &Window, start: &str) -> impl Future<Output = Option<String>> + 'static {
    let (owner, start) = (window.handle(), u32::from_str_radix(start, 16).unwrap_or(0xFFFFFF));
    // Windows has blue first.
    let turned = |colour: u32| (colour & 0xFF) << 16 | colour & 0xFF00 | colour >> 16 & 0xFF;
    let answer = aside(move || {
        let mut own = [COLORREF(0xFFFFFF); 16];
        own[0] = COLORREF(turned(start));
        let mut ask = CHOOSECOLORW {
            lStructSize: size_of::<CHOOSECOLORW>() as u32, hwndOwner: HWND(owner as _), rgbResult: COLORREF(turned(start)), lpCustColors: own.as_mut_ptr(),
            Flags: CC_ANYCOLOR | CC_FULLOPEN | CC_RGBINIT, ..Default::default()
        };
        // SAFETY: both live until it returns, which is when the window is closed.
        unsafe { ChooseColorW(&mut ask) }.as_bool().then(|| format!("{:06X}", turned(ask.rgbResult.0)))
    });
    async move { answer.await.flatten() }
}

fn found(answer: Option<Result<Vec<PathBuf>>>) -> Vec<PathBuf> {
    match answer {
        Some(Ok(paths)) => paths,
        Some(Err(error)) if error.code() != ERROR_CANCELLED.to_hresult() => { log::warn!("No dialog: {error}"); vec![] }
        _ => vec![]
    }
}

impl Window {
    /// Gives a page to another app, in the pane that Windows has for that. Where that doesn't come, the page is copied.
    /// - `name`: what stands over it there.
    pub fn share(&self, page: &str, name: &str) {
        if let Err(error) = self.show_pane(page, name) { log::warn!("Windows has no pane to share with: {error}"); copy(page) }
    }

    fn show_pane(&self, page: &str, name: &str) -> Result<()> {
        // A window has one of these for as long as it is open, and the last one that was told what to share counts.
        thread_local! { static HEARD: Cell<i64> = const { Cell::new(0) }; }
        let interop = windows::core::factory::<DataTransferManager, IDataTransferManagerInterop>()?;
        let (page, name) = (Uri::CreateUri(&HSTRING::from(page))?, HSTRING::from(name));
        unsafe {
            let manager: DataTransferManager = interop.GetForWindow(self.hwnd())?;
            let _ = manager.RemoveDataRequested(HEARD.get());
            HEARD.set(manager.DataRequested(&TypedEventHandler::<DataTransferManager, DataRequestedEventArgs>::new(move |_, asked| {
                let Some(asked) = asked.as_ref() else { return Ok(()) };
                let data = asked.Request()?.Data()?;
                data.Properties()?.SetTitle(&name)?;
                data.SetWebLink(&page)
            }))?);
            interop.ShowShareUIForWindow(self.hwnd())
        }
    }
}

/// In the viewer's browser, or whatever opens such links. Only links: a file that came from outside would be run.
pub fn open_link(link: &str) {
    let scheme = link.split(':').next().unwrap_or("");
    if !link.contains(':') || scheme.len() < 2 || scheme.eq_ignore_ascii_case("file")
        || !scheme.chars().all(|sign| sign.is_ascii_alphanumeric() || "+-.".contains(sign)) { return }
    let link = wide(link);
    drop(aside(move || {
        let mut info = SHELLEXECUTEINFOW {
            cbSize: size_of::<SHELLEXECUTEINFOW>() as u32, fMask: SEE_MASK_NOASYNC | SEE_MASK_FLAG_NO_UI, lpVerb: w!("open"),
            lpFile: PCWSTR(link.as_ptr()), nShow: SW_SHOWNORMAL.0, ..Default::default()
        };
        if let Err(error) = unsafe { ShellExecuteExW(&mut info) } { log::warn!("The link doesn't open: {error}") }
    }));
}

/// In Explorer: a file is marked in its folder, and a folder is opened.
pub fn show_file(path: &Path) {
    let path = path.to_path_buf();
    drop(aside(move || unsafe {
        let name = HSTRING::from(path.as_os_str());
        if path.is_dir() { ShellExecuteW(None, w!("explore"), &name, None, None, SW_SHOWNORMAL); return }
        let item = ILCreateFromPathW(&name);
        if item.is_null() { return }
        if let Err(error) = SHOpenFolderAndSelectItems(item, None, 0) { log::warn!("The folder doesn't open: {error}") }
        ILFree(Some(item));
    }));
}

// MARK: What PPlay opens

const CLASSES: &str = r"Software\Classes";

fn link_class() -> String { format!("{}.Link", name()) }
fn file_class() -> String { format!("{}.File", name()) }

/// Tells Windows what PPlay can open, for this viewer only. Links of a kind that nobody else has open in it from then on. What others have, and all
/// files, the viewer has to give to it in Windows' settings, where PPlay is in the list. Its own links ("pplay:…") are always its own.
pub fn register(opens: &Opens) -> impl Future<Output = bool> + 'static {
    let opens = opens.clone();
    exec::blocking(move || {
        let Ok(program) = std::env::current_exe() else { return false };
        let (program, name) = (program.to_string_lossy().into_owned(), name());
        let (command, icon) = (format!("\"{program}\" \"%1\""), format!("\"{program}\",0"));
        let mut is_done = true;
        let mut put = |key: String, what: Option<&str>, text: &str| is_done &= write(&key, what, text);
        let mut class = |class: &str, title: &str, is_link: bool| {
            let key = format!("{CLASSES}\\{class}");
            put(key.clone(), None, title);
            if is_link { put(key.clone(), Some("URL Protocol"), "") }
            put(format!("{key}\\DefaultIcon"), None, &icon);
            put(format!("{key}\\shell\\open\\command"), None, &command);
        };
        class(&link_class(), &format!("{name} link"), true);
        class(&file_class(), &opens.file_name, false);
        class(&name.to_lowercase(), &format!("URL:{name}"), true);
        for link in &opens.links { if !is_taken(link) { class(link, &format!("URL:{link}"), true) } }
        // What the settings show under "default apps".
        let about = format!("Software\\{name}\\Capabilities");
        put(about.clone(), Some("ApplicationName"), name);
        put(about.clone(), Some("ApplicationDescription"), name);
        for link in &opens.links { put(format!("{about}\\URLAssociations"), Some(link), &link_class()) }
        for ending in &opens.files {
            put(format!("{about}\\FileAssociations"), Some(&format!(".{ending}")), &file_class());
            put(format!("{CLASSES}\\.{ending}\\OpenWithProgids"), Some(&file_class()), "");
        }
        put(r"Software\RegisteredApplications".into(), Some(name), &about);
        say_it_changed();
        is_done
    })
}

fn command_of(class: &str) -> Option<String> {
    use windows::Win32::System::Registry::{HKEY_CLASSES_ROOT, RRF_RT_REG_SZ, RegGetValueW};
    let mut text = [0_u16; 1024];
    let mut length = size_of_val(&text) as u32;
    let result = unsafe {
        RegGetValueW(HKEY_CLASSES_ROOT, &wide(&format!("{class}\\shell\\open\\command")), None, RRF_RT_REG_SZ, None, Some(text.as_mut_ptr().cast()),
            Some(&mut length))
    };
    (result == ERROR_SUCCESS).then(|| super::words(&text)).filter(|text| !text.is_empty())
}

fn is_ours(class: &str) -> bool {
    let program = std::env::current_exe().map(|path| path.to_string_lossy().to_lowercase()).unwrap_or_default();
    !program.is_empty() && command_of(class).is_some_and(|command| command.to_lowercase().contains(&program))
}

/// Another app opens these links, and is still there.
fn is_taken(link: &str) -> bool {
    let Some(command) = command_of(link) else { return false };
    let program = command.strip_prefix('"').map_or_else(|| command.split(' ').next(), |rest| rest.split('"').next()).unwrap_or("");
    !is_ours(link) && Path::new(program).exists()
}

/// Takes back what [`register`] did.
pub fn unregister() -> impl Future<Output = ()> + 'static {
    exec::blocking(|| unsafe {
        let forget = |key: String| { let _ = RegDeleteTreeW(HKEY_CURRENT_USER, &wide(&key)); };
        let about = wide(&format!("Software\\{}\\Capabilities", name()));
        for (list, is_link) in [("URLAssociations", true), ("FileAssociations", false)] {
            for what in names(&format!("{about}\\{list}")) {
                if is_link { if is_ours(&what) { forget(format!("{CLASSES}\\{what}")) } }
                else { let _ = RegDeleteKeyValueW(HKEY_CURRENT_USER, &wide(&format!("{CLASSES}\\{what}\\OpenWithProgids")), &wide(&file_class())); }
            }
        }
        let _ = RegDeleteKeyValueW(HKEY_CURRENT_USER, w!(r"Software\RegisteredApplications"), &wide(name()));
        for class in [link_class(), file_class(), name().to_lowercase()] { forget(format!("{CLASSES}\\{class}")) }
        forget(about.to_string());
        say_it_changed();
    })
}

/// The names of all values of a key.
fn names(key: &str) -> Vec<String> {
    use windows::Win32::System::Registry::{HKEY, KEY_READ, RegCloseKey, RegEnumValueW, RegOpenKeyExW};
    unsafe {
        let mut open = HKEY::default();
        if RegOpenKeyExW(HKEY_CURRENT_USER, &wide(key), None, KEY_READ, &mut open) != ERROR_SUCCESS { return vec![] }
        let all = (0..).map_while(|index| {
            let mut name = [0_u16; 256];
            let mut length = name.len() as u32;
            (RegEnumValueW(open, index, Some(PWSTR(name.as_mut_ptr())), &mut length, None, None, None, None) == ERROR_SUCCESS)
                .then(|| String::from_utf16_lossy(&name[..length as usize]))
        }).collect();
        let _ = RegCloseKey(open);
        all
    }
}

fn say_it_changed() { unsafe { SHChangeNotify(SHCNE_ASSOCCHANGED, SHCNF_IDLIST, None, None) } }
