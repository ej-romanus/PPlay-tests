//! The shaders for every film that has none of its own.

use pplay_logic::player::look::{PicturePreset, PictureSettings};

use crate::player::ShaderLibrary;
use crate::prelude::*;

/// The shaders for every film that has none of its own.
pub struct ShadersPage { pub go_back: Option<Act> }

impl View for ShadersPage {
    fn body(&self, cx: &mut Cx) -> El {
        let (picked, is_writing) = (cx.state(PictureSettings::shaders), cx.state(|| false));
        let preset = KeptSetting::new(PictureSettings::PRESET.key, PicturePreset::Plain);
        let now_picked = picked.get();
        let use_all = Bind::new(move || preset.get() == PicturePreset::Own, move |on| preset.set(if on { PicturePreset::Own } else { PicturePreset::Plain }));
        NamedPage { go_back: self.go_back.clone(), ..NamedPage::new(tr!("My shaders"), els![
            (!now_picked.is_empty()).then(|| card(els![
                switch_line(use_all, line_words(tr!("Use them for every film"), tr!("Unless you chose something else for it in the player."))),
            ])),
            ShaderLibrary { picked: picked.bind(), is_hdr: None, is_writing, tests: None }.el().in_margins(),
        ]) }.el()
            .on_change(now_picked, move |_, next| {
                PictureSettings::set_shaders(next.clone());
                if next.is_empty() && preset.peek() == PicturePreset::Own { preset.set(PicturePreset::Plain) }
            })
    }
}
