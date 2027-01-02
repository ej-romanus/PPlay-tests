//! What is done to films that nothing was chosen for in the player.

use pplay_logic::player::look::{DolbyMode, FilmGrain, FilmRoom, HDRLift, HDRMode, PictureDisplay, PicturePreset, PictureSettings, Shaders};

use crate::home::home_section;
use crate::player::{PictureStepLines, anime_lines_slider};
use crate::prelude::*;
use crate::shell::follow;

/// What is done to films that nothing was chosen for in the player.
pub struct PicturePage { pub go_back: Option<Act> }

impl View for PicturePage {
    fn body(&self, cx: &mut Cx) -> El {
        let preset = KeptSetting::new(PictureSettings::PRESET.key, PicturePreset::Plain);
        let smooths_motion = KeptSetting::new(PictureSettings::MOTION.key, false);
        let upscales_anime = KeptSetting::new(PictureSettings::ANIME.key, PictureSettings::USUALLY_UPSCALES_ANIME);
        let lift = KeptSetting::new(PictureSettings::LIFT, HDRLift::Off);
        let cuts_bars = KeptSetting::new(PictureSettings::BARS.key, true);
        let sharpens_hdr = KeptSetting::new(PictureSettings::SHARP_HDR.key, true);

        let now_preset = preset.get();
        let now_anime = upscales_anime.get();
        let shaders = PictureSettings::shaders();
        let choices: Vec<PicturePreset> = PicturePreset::ALL.iter().copied().filter(|one| *one != PicturePreset::Own || !shaders.is_empty()).collect();

        let main = vstack(13.0, els![
            home_section(tr!("Sharper and cleaner"), card(ruled([
                Some(choice_line(tr!("Usual picture"), None, choices, preset.bind(), |one| one.name())),
                Some(row_line(tr!("My shaders")).value(Shaders::title(&shaders, false).unwrap_or_else(|| tr!("None"))).button(|| follow(SettingsStep::Shaders))),
                Some(switch_line(smooths_motion.bind(), line_words(tr!("Smoother motion"), tr!("Uses more battery. In Apple’s player it is for films up to 1280 by 720.")))),
                Some(switch_line(upscales_anime.bind(), line_words(tr!("Upscale anime"), tr!("Lines as sharp as if they had just been drawn. Older anime keeps its grain and its painted look.")))),
                now_anime.then(|| anime_lines_slider(|| {}).pad_x(14.0).pad_bottom(8.0)),
            ].into_iter().flatten()))).el(),
            now_anime.then(|| remark(tr!("“Upscale anime” works in Apple’s player, for anime up to 1080p without HDR that is shown clearly larger than it is, and takes the place of presets and your own shaders there."))),
            remark(tr!("%@. Presets work in both players, and leave films in HDR or 4K as they were made. Your own shaders and the colours work on every film. For one film or series, choose it in the player.", now_preset.about())),
        ]).align(H::Leading);

        let hdr_lift = PictureDisplay::shows_hdr().then(|| {
            let now_lift = lift.get();
            vstack(13.0, els![
                home_section(tr!("Ordinary films in HDR"), card(els![choice_line(tr!("Strength"), None, HDRLift::ALL.to_vec(), lift.bind(), |one| one.name())])).el(),
                remark(tr!("%@ Makes the lights of films, series and anime without HDR shine. It uses more battery. You can change it for one title in the player, under Picture.", now_lift.about())),
            ]).align(H::Leading)
        });

        NamedPage { go_back: self.go_back.clone(), ..NamedPage::new(tr!("Picture"), els![
            main,
            contrast_and_grain(),
            vstack(13.0, els![
                home_section(tr!("Size of the picture"), card(els![switch_line(sharpens_hdr.bind(), line_words(tr!("Sharper in HDR and Dolby Vision too"), tr!("Uses more battery. Not in Low Power Mode.")))])).el(),
                remark(tr!("Keeps the finest detail when a film is larger or smaller than this screen. HDR films keep their own brightness.")),
            ]).align(H::Leading),
            vstack(13.0, els![
                home_section(tr!("Black bars"), card(els![switch_line(cuts_bars.bind(), line_words(tr!("Leave out bars that are part of a film"), tr!("Where that makes the film larger.")))])).el(),
                remark(tr!("Films from a Blu-ray often have black bars that belong to the file. PPlay cuts them off, so the film fills more of the screen.")),
            ]).align(H::Leading),
            hdr_lift,
            remark(tr!("Contrast, grain and HDR work in Apple’s player, and are off in Low Power Mode.")),
            for_experts(cx),
        ]) }.el()
    }
}

fn contrast_and_grain() -> El {
    let room = KeptSetting::new(PictureSettings::ROOM.key, FilmRoom::USUAL);
    let grain = KeptSetting::new(PictureSettings::GRAIN.key, FilmGrain::Off);
    part(move |_| {
        let now_room = room.get();
        vstack(20.0, els![
            vstack(13.0, els![
                home_section(tr!("Contrast"), card(els![choice_line(tr!("Room you watch in"), None, FilmRoom::ALL.to_vec(), room.bind(), |one| one.name())])).el(),
                remark(tr!("%@ Films are finished in a dark room, and Apple’s player makes their dark parts brighter for daylight. Works on films without HDR.", now_room.about())),
            ]).align(H::Leading),
            vstack(13.0, els![
                home_section(tr!("Film grain"), card(els![choice_line(tr!("Add grain"), None, FilmGrain::ALL.to_vec(), grain.bind(), |one| one.name())])).el(),
                remark(tr!("Streaming removes a film’s fine grain, and faces can look like plastic. This puts some back. Works on films without HDR, not on animation.")),
            ]).align(H::Leading),
        ]).align(H::Leading)
    })
}

fn for_experts(cx: &mut Cx) -> El {
    let dolby = KeptSetting::new(PictureSettings::DOLBY, DolbyMode::USUAL);
    let second_layer = KeptSetting::new(PictureSettings::SECOND_LAYER.key, true);
    let hdr = KeptSetting::new(PictureSettings::HDR.key, HDRMode::Automatic);
    let margin = cx.measures().margin();
    let now_dolby = dolby.get();
    vstack(20.0, els![
        text(tr!("For experts")).title_lettering(28.0).pad_x(margin).pad_top(16.0).says(Says { role: Some(Role::Heading), ..Says::default() }),
        home_section(tr!("Fine-tune the presets"), card(els![PictureStepLines { changed: Rc::new(|| {}) }.el().padding(14.0)])).el(),
        vstack(13.0, els![
            home_section(tr!("Shaders on Dolby Vision"), card(els![choice_line(tr!("Dolby Vision"), None, DolbyMode::ALL.to_vec(), dolby.bind(), |one| one.name())])).el(),
            remark(now_dolby.about()),
        ]).align(H::Leading),
        vstack(13.0, els![
            home_section(tr!("Dolby Vision from 4K Blu-rays"), card(els![switch_line(second_layer.bind(), line_words(tr!("Add the extra layer"), tr!("Uses more battery. Not in Low Power Mode.")))])).el(),
            remark(tr!("Some of these films keep part of their picture in a second layer that Apple’s player leaves out. PPlay adds it while no shaders are on. If the device can’t keep up, you see Apple’s picture.")),
        ]).align(H::Leading),
        vstack(13.0, els![
            home_section(tr!("HDR in mpv"), card(els![choice_line(tr!("HDR films in mpv"), None, HDRMode::ALL.to_vec(), hdr.bind(), |one| one.name())])).el(),
            remark(tr!("Dolby Vision and most HDR films play in Apple’s player, which shows them in full. This is for the others.")),
        ]).align(H::Leading),
    ]).align(H::Leading)
}
