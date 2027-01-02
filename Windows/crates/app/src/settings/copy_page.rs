//! The settings as a file, and back from it.

use std::path::PathBuf;

use pplay_logic::settings::SettingsFile;
use pplay_window::FileWish;

use crate::prelude::*;

/// The settings as a file, and back from it.
pub struct CopyPage { pub go_back: Option<Act> }

impl View for CopyPage {
    fn body(&self, cx: &mut Cx) -> El {
        let (picked, note) = (cx.state(|| None::<PathBuf>), cx.state(|| None::<(Icon, String, String)>));
        let save = move || {
            let Some(window) = MainWindow::shared().window() else { return };
            let wish = FileWish { title: tr!("Save or send the file"), name: Some("PPlay settings.plist".into()), kinds: vec![("Property List".into(), vec!["plist".into()])], ..FileWish::default() };
            let asked = pplay_window::ask_where_to_save(&window, wish);
            spawn(async move {
                let Some(file) = asked.await else { return };
                let Some(data) = SettingsFile::write() else { return };
                match blocking(move || pplay_base::places::write_whole(&file, &data)).await {
                    Ok(()) => note.set(Some((Icon::Check, tr!("Done"), tr!("This device now has the settings from the file.")))),
                    Err(problem) => note.set(Some((Icon::Info, tr!("The file wasn’t used"), problem.to_string()))),
                }
            });
        };
        let choose = move || {
            let Some(window) = MainWindow::shared().window() else { return };
            let wish = FileWish { title: tr!("Use a settings file"), kinds: vec![("Property List".into(), vec!["plist".into()])], ..FileWish::default() };
            let asked = pplay_window::ask_for_files(&window, wish);
            spawn(async move { if let Some(file) = asked.await.into_iter().next() { picked.set(Some(file)) } });
        };
        let is_asking = Bind::new(move || picked.with(Option::is_some), move |on| if !on { picked.set(None) });
        NamedPage { go_back: self.go_back.clone(), ..NamedPage::new(tr!("Copy your settings"), els![
            remark(tr!("Everything you chose in Settings, in one small file. Send it to your other device and open it here on that one. Your account, add-ons, searches and what you watched aren’t in it.")),
            card(ruled([
                row_line(tr!("Save or send the file")).icon(Icon::Send).opens(false).button(save),
                row_line(tr!("Use a settings file")).icon(Icon::Doc).opens(false).button(choose),
            ])),
            note.get().map(|(show, title, words)| message(show, title, words).in_margins()),
        ]) }.el()
            .dialog(is_asking, move || {
                Dialog::new(tr!("Use these settings?")).message(tr!("They take the place of the ones on this device."))
                    .button(tr!("Use them"), ButtonRole::Usual, move || {
                        let Some(file) = picked.peek() else { return };
                        match SettingsFile::take(&file) {
                            Ok(()) => note.set(Some((Icon::Check, tr!("Done"), tr!("This device now has the settings from the file.")))),
                            Err(problem) => note.set(Some((Icon::Info, tr!("The file wasn’t used"), problem))),
                        }
                    })
                    .button(tr!("Cancel"), ButtonRole::Cancel, || {})
            })
    }
}
