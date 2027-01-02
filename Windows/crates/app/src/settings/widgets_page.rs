//! Widgets and Spotlight belong to Apple's systems and aren't shown in Settings on Windows.

use crate::prelude::*;

pub struct WidgetsPage { pub go_back: Option<Act> }

impl View for WidgetsPage {
    fn body(&self, _: &mut Cx) -> El {
        NamedPage { go_back: self.go_back.clone(), ..NamedPage::new(tr!("Widgets and Spotlight"), els![
            remark(tr!("They show what you are watching and what comes out next. A tap continues the film or opens the series.")),
        ]) }.el()
    }
}
