//! What is done to the sound, for each of the things it can come out of.

use pplay_base::dates;
use pplay_logic::player::look::{SoundLook, SoundOutput, SoundSettings};

use crate::player::step_line;
use crate::prelude::*;

/// What is done to the sound, for each of the things it can come out of.
pub struct SoundPage { pub go_back: Option<Act> }

impl View for SoundPage {
    fn body(&self, cx: &mut Cx) -> El {
        let output = cx.state(|| SoundOutput::Speakers);
        let look = cx.state(|| SoundSettings::look(output.peek()));
        let keeps_voices = KeptSetting::new(SoundSettings::VOICES.key, true);
        let now_output = output.get();
        let now_look = look.get();

        let chips = scroll(Axis::Across, hstack(6.0, SoundOutput::ALL.iter().map(|&one| {
            chip(one.name(), one == now_output, move || {
                output.set(one);
                look.set(SoundSettings::look(one));
            }).id(one.raw())
        }).collect()).in_margins()).no_bar().el();

        let mut rows: Vec<El> = SoundLook::switches().into_iter().map(|one| {
            let bind = Bind::new(move || look.with(|now| (one.get)(now)), move |on| look.update(|now| (one.set)(now, on)));
            switch_line(bind, line_words(one.name, one.note))
        }).collect();
        let boost_words = if now_look.boost > 0.0 { format!("+{}", dates::percent(now_look.boost)) } else { tr!("Off") };
        rows.push(step_line(tr!("Louder"), boost_words, move |step| look.update(|now| now.boost_by(step * 0.1))).pad_x(14.0).pad_y(5.0));
        rows.push(step_line(tr!("Audio delay"), tr!("%@ s", dates::decimals(now_look.delay, 2, 2)), move |step| look.update(|now| now.delay_by(step * 0.05))).pad_x(14.0).pad_y(5.0));

        let spatial = Bind::new(move || look.with(|now| now.spatial), move |on| look.update(|now| now.spatial = on));
        NamedPage { go_back: self.go_back.clone(), ..NamedPage::new(tr!("Sound"), els![
            vstack(13.0, els![chips, remark(tr!("Each output keeps its own settings, so your headphones don’t change the speakers."))]).align(H::Leading),
            vstack(13.0, els![card(ruled(rows)), remark(tr!("Dolby Atmos and DTS:X play as ordinary surround while one of these is on."))]).align(H::Leading),
            card(ruled([
                switch_line(spatial, line_words(tr!("Spatial audio for stereo"), tr!("Lets headphones that can do it spread stereo around you."))),
                switch_line(keeps_voices.bind(), line_words(tr!("Natural voices at other speeds"), tr!("Off, a faster film sounds higher and a slower one lower. This counts for every output."))),
            ])),
        ]) }.el()
            .on_change(now_look, move |_, next| SoundSettings::keep(next, output.peek()))
    }
}
