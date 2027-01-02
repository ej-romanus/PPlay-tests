//! What PPlay may tell while it is closed.

use pplay_logic::updates::{NoticeSubject, Notices};

use crate::prelude::*;

/// What PPlay may tell while it is closed.
pub struct NoticesPage { pub go_back: Option<Act> }

impl View for NoticesPage {
    fn body(&self, _: &mut Cx) -> El {
        let notices = Notices::shared();
        let switch = |subject: NoticeSubject| {
            Bind::new(move || notices.wants(subject), move |on| { spawn(async move { Notices::shared().set(subject, on).await }); })
        };
        let refused = notices.is_refused().then(|| {
            vstack(14.0, els![
                message(Icon::Info, tr!("Notifications are off for PPlay"), tr!("Switch them on in the settings of this device, then try again here.")),
                ThemeButton::new(ButtonLook::Quiet).height(50.0).fills().button(|| open_link("ms-settings:notifications"), text(tr!("Open its settings"))),
            ]).align(H::Leading).in_margins()
        });
        NamedPage { go_back: self.go_back.clone(), ..NamedPage::new(tr!("Notifications"), els![
            card(ruled([
                switch_line(switch(NoticeSubject::Episodes), line_words(tr!("New episodes"), tr!("On the day they come out, for the series in your library"))),
                switch_line(switch(NoticeSubject::Downloads), line_words(tr!("Finished downloads"), tr!("When a film or episode is ready to watch"))),
            ])),
            refused,
            remark(tr!("Episodes that come out at night are announced in the morning. Open PPlay now and then, so it knows what comes next.")),
        ]) }.el()
    }
}
