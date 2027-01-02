//! Windows' own controls for the film, and its messages.
//!
//! The controls are another process, and each word to them can take milliseconds, so a thread of its own says them, in order. What is pressed comes
//! back on a thread of Windows'.

use std::cell::RefCell;
use std::future::Future;
use std::sync::mpsc;
use std::time::{SystemTime, UNIX_EPOCH};

use pplay_base::exec::{self, Door};
use windows::Data::Xml::Dom::XmlDocument;
use windows::Foundation::{DateTime, TimeSpan, TypedEventHandler};
use windows::Media::*;
use windows::Storage::Streams::{IRandomAccessStream, RandomAccessStreamReference};
use windows::UI::Notifications::*;
use windows::Win32::Foundation::HWND;
use windows::Win32::System::Com::{COINIT_MULTITHREADED, CoInitializeEx, CoUninitialize};
use windows::Win32::System::WinRT::ISystemMediaTransportControlsInterop;
use windows::Win32::UI::Shell::SHCreateMemStream;
use windows::core::{HSTRING, Result, factory};

use super::{Window, input::Source, office, shell, system::write, wide};
use crate::{Event, Key, Media, Note};

/// Windows counts time in tenths of a microsecond.
const TICKS: f64 = 1e7;
/// From 1601, where Windows begins, to 1970, in seconds.
const BEFORE_1970: f64 = 11_644_473_600.0;

// MARK: Controls

enum Word { Show(isize, Box<Media>), Hide(isize) }

#[derive(Default)]
pub(crate) struct Controls { to: RefCell<Option<mpsc::Sender<Word>>>, told: RefCell<Option<(isize, Media)>> }

impl Controls {
    fn say(&self, word: Word) {
        let mut to = self.to.borrow_mut();
        if to.is_none() {
            let (sender, words) = mpsc::channel();
            let door = Door::new();
            if let Err(error) = std::thread::Builder::new().name("media controls".into()).spawn(move || listen(&words, &door)) {
                log::error!("No media controls: {error}");
                return
            }
            *to = Some(sender);
        }
        if let Some(to) = to.as_ref() { let _ = to.send(word); }
    }

    pub(super) fn close(&self, hwnd: HWND) {
        let number = hwnd.0 as isize;
        if self.told.borrow().as_ref().is_some_and(|(other, _)| *other == number) { self.told.take(); self.say(Word::Hide(number)) }
    }
    pub(super) fn end(&self) { self.to.take(); self.told.take(); }
}

impl Window {
    /// The film that plays, for the media keys and the system's own controls. `None` when there is none any more.
    pub fn set_media(&self, media: Option<Media>) {
        let controls = &office().media;
        let Some(media) = media else { return controls.close(self.hwnd()) };
        let now = (self.handle(), media);
        if controls.told.borrow().as_ref() == Some(&now) { return }
        controls.say(Word::Show(now.0, Box::new(now.1.clone())));
        *controls.told.borrow_mut() = Some(now);
    }
}

fn listen(words: &mpsc::Receiver<Word>, door: &Door) {
    unsafe { let _ = CoInitializeEx(None, COINIT_MULTITHREADED); }
    let mut open: Option<(isize, SystemMediaTransportControls, Option<Media>)> = None;
    while let Ok(mut word) = words.recv() {
        // Only the last word counts.
        while let Ok(later) = words.try_recv() { word = later }
        let (Word::Show(hwnd, _) | Word::Hide(hwnd)) = word;
        if open.as_ref().is_some_and(|(other, ..)| *other != hwnd) { if let Some((_, controls, _)) = open.take() { let _ = controls.SetIsEnabled(false); } }
        match word {
            Word::Hide(_) => if let Some((_, controls, _)) = open.take() {
                let _ = controls.SetPlaybackStatus(MediaPlaybackStatus::Closed);
                let _ = controls.DisplayUpdater().and_then(|shows| { shows.ClearAll()?; shows.Update() });
                let _ = controls.SetIsEnabled(false);
            },
            Word::Show(_, media) => {
                if open.is_none() {
                    match begin(hwnd, door) {
                        Ok(controls) => open = Some((hwnd, controls, None)), Err(error) => { log::info!("No media controls: {error}"); continue }
                    }
                }
                let Some((_, controls, before)) = &mut open else { continue };
                if let Err(error) = show(controls, &media, before.as_ref()) { log::info!("The media controls don't listen: {error}") }
                *before = Some(*media);
            }
        }
    }
    drop(open);
    unsafe { CoUninitialize() }
}

fn begin(hwnd: isize, door: &Door) -> Result<SystemMediaTransportControls> {
    // SAFETY: a window of this process. Windows looks whether it is still there.
    let controls: SystemMediaTransportControls = unsafe {
        factory::<SystemMediaTransportControls, ISystemMediaTransportControlsInterop>()?.GetForWindow(HWND(hwnd as _))?
    };
    let tell = move |door: &Door, work: fn(&Window, Key), key: Key| door.send(move || if let Some(window) = window_of(hwnd) { work(&window, key) });
    let pressed = door.clone();
    controls.ButtonPressed(&TypedEventHandler::<SystemMediaTransportControls, SystemMediaTransportControlsButtonPressedEventArgs>::new(move |_, what| {
        let key = match what.ok()?.Button()? {
            SystemMediaTransportControlsButton::Play => Key::Play, SystemMediaTransportControlsButton::Pause => Key::Pause,
            SystemMediaTransportControlsButton::Stop => Key::Stop,
            SystemMediaTransportControlsButton::Next => Key::Next, SystemMediaTransportControlsButton::Previous => Key::Previous, _ => return Ok(()),
        };
        tell(&pressed, |window, key| { window.media_key(key, Source::Controls); }, key);
        Ok(())
    }))?;
    let moved = door.clone();
    controls.PlaybackPositionChangeRequested(&TypedEventHandler::<SystemMediaTransportControls, PlaybackPositionChangeRequestedEventArgs>::new(move |_, what| {
        let to = what.ok()?.RequestedPlaybackPosition()?.Duration as f64 / TICKS;
        moved.send(move || if let Some(window) = window_of(hwnd) { window.tell(Event::PlayFrom(to)); });
        Ok(())
    }))?;
    controls.SetIsPlayEnabled(true)?;
    controls.SetIsPauseEnabled(true)?;
    controls.SetIsStopEnabled(true)?;
    controls.SetIsEnabled(true)?;
    Ok(controls)
}

fn window_of(hwnd: isize) -> Option<Window> { office().list().into_iter().find(|window| window.handle() == hwnd) }

fn show(controls: &SystemMediaTransportControls, media: &Media, before: Option<&Media>) -> Result<()> {
    controls.SetIsNextEnabled(media.has_next)?;
    controls.SetIsPreviousEnabled(media.has_previous)?;
    // Only what changed: the picture is large, and the controls blink when they get it.
    if before.is_none_or(|before| (&before.title, &before.detail, &before.picture) != (&media.title, &media.detail, &media.picture)) {
        let shows = controls.DisplayUpdater()?;
        shows.ClearAll()?;
        shows.SetType(MediaPlaybackType::Video)?;
        let words = shows.VideoProperties()?;
        words.SetTitle(&wide(&media.title))?;
        words.SetSubtitle(&wide(&media.detail))?;
        if let Some(stream) = media.picture.as_ref().and_then(|picture| unsafe { SHCreateMemStream(Some(picture)) }) {
            use windows::Win32::System::WinRT::{BSOS_DEFAULT, CreateRandomAccessStreamOverStream};
            let stream: IRandomAccessStream = unsafe { CreateRandomAccessStreamOverStream(&stream, BSOS_DEFAULT)? };
            shows.SetThumbnail(&RandomAccessStreamReference::CreateFromStream(&stream)?)?;
        }
        shows.Update()?;
    }
    controls.SetPlaybackStatus(if media.is_playing { MediaPlaybackStatus::Playing } else { MediaPlaybackStatus::Paused })?;
    controls.SetPlaybackRate(if media.speed > 0.0 { media.speed } else { 1.0 })?;
    let span = |seconds: f64| TimeSpan { Duration: (seconds.max(0.0) * TICKS) as i64 };
    let line = SystemMediaTransportControlsTimelineProperties::new()?;
    line.SetStartTime(span(0.0))?;
    line.SetMinSeekTime(span(0.0))?;
    line.SetEndTime(span(media.length))?;
    line.SetMaxSeekTime(span(media.length))?;
    line.SetPosition(span(media.time.min(media.length)))?;
    controls.UpdateTimelineProperties(&line)
}

// MARK: Messages

/// Windows only shows messages of apps that it knows.
fn notifier() -> Result<ToastNotifier> {
    static KNOWN: std::sync::Once = std::sync::Once::new();
    KNOWN.call_once(|| {
        let key = format!(r"Software\Classes\AppUserModelId\{}", shell::app_id());
        write(&key, Some("DisplayName"), shell::name());
    });
    ToastNotificationManager::CreateToastNotifierWithId(&wide(&shell::app_id()))
}

/// Names can be longer than what Windows takes for one. The same every time, also after PPlay was started again.
fn tag(id: &str) -> HSTRING {
    let hash = id.bytes().fold(0xcbf2_9ce4_8422_2325_u64, |hash, byte| (hash ^ byte as u64).wrapping_mul(0x100_0000_01b3));
    wide(&format!("{hash:016x}"))
}
/// The name itself, as far as there is room for it.
fn group(id: &str) -> HSTRING { HSTRING::from_wide(&id.encode_utf16().take(64).collect::<Vec<_>>()) }

fn escaped(text: &str) -> String {
    let mut all = String::with_capacity(text.len() + 16);
    for letter in text.chars() {
        match letter {
            '&' => all.push_str("&amp;"), '<' => all.push_str("&lt;"), '>' => all.push_str("&gt;"), '"' => all.push_str("&quot;"),
            // These can't be in such a text at all.
            letter if letter.is_control() && letter != '\n' => {}
            letter => all.push(letter),
        }
    }
    all
}

/// A click opens a link, and Windows starts PPlay for it if it doesn't run.
fn words(note: &Note, is_quiet: bool) -> String {
    let opens = if note.opens.is_empty() { format!("{}:", shell::name().to_lowercase()) } else { note.opens.clone() };
    format!(concat!(r#"<toast activationType="protocol" launch="{}"><visual><binding template="ToastGeneric">"#,
                    "<text>{}</text><text>{}</text></binding></visual>{}</toast>"),
            escaped(&opens), escaped(&note.title), escaped(&note.text), if is_quiet { r#"<audio silent="true"/>"# } else { "" })
}

fn put(note: &Note, is_quiet: bool) -> Result<()> {
    let notifier = notifier()?;
    let text = XmlDocument::new()?;
    text.LoadXml(&wide(&words(note, is_quiet)))?;
    forget(&notifier, &note.id);
    let now = SystemTime::now().duration_since(UNIX_EPOCH).map_or(0.0, |time| time.as_secs_f64());
    match note.at.filter(|at| *at > now + 1.0) {
        Some(at) => {
            let toast = ScheduledToastNotification::CreateScheduledToastNotification(&text, DateTime { UniversalTime: ((at + BEFORE_1970) * TICKS) as i64 })?;
            toast.SetTag(&tag(&note.id))?;
            toast.SetGroup(&group(&note.id))?;
            notifier.AddToSchedule(&toast)
        }
        None => {
            // One with the same two names takes the place of the old one.
            let toast = ToastNotification::CreateToastNotification(&text)?;
            toast.SetTag(&tag(&note.id))?;
            toast.SetGroup(&group(&note.id))?;
            notifier.Show(&toast)
        }
    }
}

fn waiting(notifier: &ToastNotifier) -> Vec<ScheduledToastNotification> {
    notifier.GetScheduledToastNotifications().map(|all| all.into_iter().collect()).unwrap_or_default()
}

fn forget(notifier: &ToastNotifier, id: &str) {
    let tag = tag(id);
    for toast in waiting(notifier) { if toast.Tag().is_ok_and(|other| other == tag) { let _ = notifier.RemoveFromSchedule(&toast); } }
}

/// Whether the viewer lets PPlay say anything. Windows doesn't ask; it is in its settings.
pub fn notes_allowed() -> impl Future<Output = bool> + 'static {
    exec::blocking(|| match notifier().and_then(|notifier| notifier.Setting()) {
        Ok(setting) => setting == NotificationSetting::Enabled,
        Err(error) => { log::info!("No messages: {error}"); false }
    })
}

/// The names of those whose time hasn't come. A name that is longer than 64 letters comes back without the rest.
pub fn notes_waiting() -> impl Future<Output = Vec<String>> + 'static {
    exec::blocking(|| {
        let Ok(notifier) = notifier() else { return vec![] };
        waiting(&notifier).iter().filter_map(|toast| toast.Group().ok()).map(|id| id.to_string()).collect()
    })
}

/// Returns whether Windows took it. It never comes with a sound while PPlay is in front, where a film may play.
pub fn put_note(note: Note) -> impl Future<Output = bool> + 'static {
    let is_quiet = note.at.is_none() && office().list().iter().any(Window::is_focused);
    exec::blocking(move || put(&note, is_quiet).inspect_err(|error| log::info!("No message: {error}")).is_ok())
}

/// Also takes it away again if it was shown already.
pub fn drop_note(id: &str) -> impl Future<Output = ()> + 'static {
    let id = id.to_string();
    exec::blocking(move || {
        if let Ok(notifier) = notifier() { forget(&notifier, &id) }
        let _ = ToastNotificationManager::History().and_then(|all| all.RemoveGroupedTagWithId(&tag(&id), &group(&id), &wide(&shell::app_id())));
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_message_is_written_so_that_nothing_breaks_it() {
        let note = Note { id: "a".into(), title: "Tom & <Jerry>".into(), text: "“Ready”\u{1}".into(), at: None, opens: "pplay:title?a=1&b=\"2\"".into() };
        let words = words(&note, true);
        assert!(words.contains("<text>Tom &amp; &lt;Jerry&gt;</text><text>“Ready”</text>"), "{words}");
        assert!(words.contains("launch=\"pplay:title?a=1&amp;b=&quot;2&quot;\"") && words.contains("silent"));
        assert_eq!(tag("episode tt1").len(), 16);
        assert_ne!(tag("episode tt1"), tag("episode tt2"));
        assert_eq!(group(&"x".repeat(100)).len(), 64);
    }
}
