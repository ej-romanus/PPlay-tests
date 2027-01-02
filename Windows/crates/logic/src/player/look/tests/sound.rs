use super::*;
use pplay_base::Date;

#[test]
fn steps_leave_no_crumbs() {
    let mut look = SoundLook::default();
    for _ in 0..3 { look.delay_by(0.05) }
    assert_eq!(look.delay, 0.15);
    for _ in 0..3 { look.delay_by(-0.05) }
    assert!(look.delay == 0.0 && !look.changes_sound());
    for _ in 0..50 { look.delay_by(-0.05) }
    assert_eq!(look.delay, -1.0);
    for _ in 0..20 { look.boost_by(0.1) }
    assert!(look.boost == 1.0 && look.engine().boost == 2.0);
}

#[test]
fn each_output_keeps_its_own() {
    Settings::alone();
    let look = SoundLook { night: true, delay: 0.2, ..SoundLook::default() };
    SoundSettings::keep(&look, SoundOutput::Bluetooth);
    assert_eq!(SoundSettings::look(SoundOutput::Bluetooth), look);
    assert_eq!(SoundSettings::look(SoundOutput::Speakers), SoundLook::default());
    assert!(SoundLook::default().spatial && !SoundLook::default().changes_sound());
    let kept = String::from_utf8(Settings::data("SoundFor.bluetooth").unwrap()).unwrap();
    assert!(kept.contains(r#""clearsVoices":false"#), "{kept}");
}

#[test]
fn outputs() {
    assert!(SoundOutput::of(SoundConnection::Bluetooth) == SoundOutput::Bluetooth && SoundOutput::of(SoundConnection::Headphones) == SoundOutput::Wired);
    assert!(SoundOutput::of(SoundConnection::Hdmi) == SoundOutput::Screen && SoundOutput::of(SoundConnection::Other) == SoundOutput::Speakers);
}

#[test]
fn late_pictures_are_told_by_stretch() {
    let (mut late, begun) = (LatePictures::default(), Date::now());
    let load = |skipped, late, changes| PictureLoad { milliseconds: 12.4, limit: 41.7, skipped, late, changes, ..PictureLoad::default() };
    assert_eq!(late.begins(Some("no panel"), Some(&load(2, 1, 0)), begun), None);
    assert_eq!(late.begins(Some("picture"), Some(&load(2, 1, 0)), begun + 5.0), None, "none was late");
    assert_eq!(late.begins(Some("sound"), Some(&load(5, 1, 1)), begun + 15.0).as_deref(),
               Some("Late pictures, picture, 10 s: 3 skipped and 0 late, shaders 12 of 41 ms, shaders changed 1 times"));
    assert_eq!(late.begins(None, Some(&load(1, 0, 1)), begun + 16.0).as_deref(), Some("Late pictures, sound, 1 s: 1 skipped and 0 late, shaders 12 of 41 ms"), "counted anew");
}

#[test]
fn light_as_it_is_stored() {
    // The marks of HDR10: black, 100 nits, and the most there is.
    assert!(LightCheck::code(0.0) == 64 && LightCheck::code(100.0) == 509 && LightCheck::code(10000.0) == 940);
    let words = LightCheck::words("HDR 4.0 of 16.0 times white", &[("known", LightCheck::NITS.map(|nits| nits / 100.0))]);
    assert!(words.starts_with("HDR on this device, HDR 4.0 of 16.0 times white, of 0 0.05 0.1 0.2 0.5 1 2 5 10 20 50 100 203 400 1000 4000 nits: known 0 0.05"), "{words}");
}
