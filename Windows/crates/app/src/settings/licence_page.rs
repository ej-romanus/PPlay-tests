//! The full text of one open-source licence.

use crate::prelude::*;

/// The full text of one open-source licence.
pub struct LicencePage { pub licence: Licence, pub go_back: Option<Act> }

impl View for LicencePage {
    fn body(&self, cx: &mut Cx) -> El {
        let theme = cx.theme();
        let paragraphs: Vec<El> = self.licence.text.split("\n\n").enumerate().map(|(at, paragraph)| {
            text(paragraph).lettering(13.0, Regular).fg(theme.text).fixed(false, true).fill_width(H::Leading).id(at)
        }).collect();
        NamedPage { go_back: self.go_back.clone(), ..NamedPage::new(self.licence.name.clone(), els![
            lazy_vstack(12.0, paragraphs).align(H::Leading).in_margins(),
        ]) }.el()
    }
}
