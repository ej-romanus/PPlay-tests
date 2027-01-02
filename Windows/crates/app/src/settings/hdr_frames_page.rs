//! The HDR training collector runs on macOS and iOS only.

use crate::prelude::*;

pub struct HdrFramesPage { pub go_back: Option<Act> }

impl View for HdrFramesPage {
    fn body(&self, _: &mut Cx) -> El {
        NamedPage { go_back: self.go_back.clone(), ..NamedPage::new("HDR training frames", els![
            remark("PPlay seeks straight to keyframes without downloading or storing the films. Each film becomes one small .npz file (up to 240 matched 128×64 pairs), matching frames.py. You can also pick two copies directly from any title’s Sources sheet."),
        ]) }.el()
    }
}
