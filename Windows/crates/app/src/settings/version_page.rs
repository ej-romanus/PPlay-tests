//! Which version this is, and what went wrong in it.

use pplay_base::dates::Style;
use pplay_logic::updates::{Report, ReportKind, Reports};
use pplay_window::FileWish;

use crate::home::home_section;
use crate::prelude::*;
use crate::shell::follow;

/// The app's version number, as shown in Settings.
pub fn version_number() -> String { env!("CARGO_PKG_VERSION").to_owned() }

/// Which version this is, and what went wrong in it.
pub struct VersionPage { pub go_back: Option<Act> }

impl View for VersionPage {
    fn body(&self, cx: &mut Cx) -> El {
        let (theme, reports) = (cx.theme(), Reports::shared());
        let all = reports.all();
        let crashes = if all.is_empty() {
            home_section(tr!("Crashes"), remark(tr!("None so far. If PPlay ever crashes or freezes, that is noted here, and stays on this device until you share it."))).el()
        } else {
            let rows = all.iter().map(|report| report_line(report, &theme).id(report.id.clone()));
            let save = ThemeButton::new(ButtonLook::Main).height(46.0).padding(18.0).button(|| {
                let Some(window) = MainWindow::shared().window() else { return };
                let wish = FileWish { title: tr!("Share"), name: Some("Crash reports.json".into()), kinds: vec![("JSON".into(), vec!["json".into()])], ..FileWish::default() };
                let asked = pplay_window::ask_where_to_save(&window, wish);
                spawn(async move {
                    let Some(file) = asked.await else { return };
                    if let Some(data) = serde_json::to_vec_pretty(&*Reports::shared().all()).ok() {
                        let _ = blocking(move || pplay_base::places::write_whole(&file, &data)).await;
                    }
                });
            }, caption(tr!("Share"), Icon::Send, 20.0));
            let clear = ThemeButton::new(ButtonLook::Quiet).height(46.0).padding(18.0).button(|| Reports::shared().clear(), text(tr!("Clear")));
            home_section(tr!("Crashes"), vstack(14.0, els![
                card(ruled(rows)),
                hstack(10.0, els![save, clear]).in_margins(),
                remark(tr!("What is shared says where in the app it happened, on what device and which version. It names nothing that you watched.")),
            ]).align(H::Leading)).el()
        };
        NamedPage { go_back: self.go_back.clone(), ..NamedPage::new(tr!("This version"), els![
            card(ruled([
                row_line(tr!("Version")).icon(Icon::Info).value(version_number()).opens(false).el(),
                row_line(tr!("Acknowledgements")).icon(Icon::Doc).button(|| follow(SettingsStep::Acknowledgements)),
            ])),
            crashes,
        ]) }.el()
    }
}

fn report_line(report: &Report, theme: &Theme) -> El {
    let head = if report.kind == ReportKind::Crash { tr!("It crashed") } else { tr!("It froze") };
    let mut parts = vec![report.date.formatted(Style::DayAndYear), tr!("version %@", report.version)];
    if !report.reason.is_empty() { parts.push(report.reason.clone()) }
    vstack(2.0, els![
        text(head).lettering(16.0, Medium).fg(theme.text),
        text(parts.join(", ")).lettering(13.0, Regular).fg(theme.muted).line_limit(3),
    ]).align(H::Leading).fill_width(H::Leading).min_height(54.0).pad_x(14.0).pad_y(8.0)
        .says(Says { is_whole: true, ..Says::default() })
}
