//! How subtitles look and where they stand, for all films or for anime alone.

use pplay_base::dates;
use pplay_logic::player::PlaybackSettings;
use pplay_logic::player::look::{StyledSubtitles, SubtitleLook, SubtitleSettings, SubtitleSpot, colour};

use crate::player::{SubtitleBlock, step_line, style_tiles};
use crate::prelude::*;
use crate::shell::follow;

/// How subtitles look and where they stand, for all films or for anime alone.
pub struct SubtitlesPage { pub is_anime: bool, pub go_back: Option<Act> }

impl View for SubtitlesPage {
    fn body(&self, cx: &mut Cx) -> El {
        let is_anime = self.is_anime;
        let look = cx.state(|| SubtitleSettings::look(is_anime));
        let differs = cx.state(SubtitleSettings::anime_differs);
        let fits = KeptSetting::new(SubtitleSettings::FITS, SubtitleSettings::FITS_USUALLY);
        let hides_sounds = KeptSetting::new(SubtitleSettings::HIDES_SOUNDS, false);
        let (now_look, now_differs) = (look.get(), differs.get());

        let anime_switch = is_anime.then(|| card(els![
            switch_line(differs.bind(), line_words(tr!("A look of their own"), tr!("Otherwise they look like those of all other films."))),
        ]));
        let look_part = (!is_anime || now_differs).then(|| look_lines(is_anime, &now_look, look));
        let below = (!is_anime).then(|| {
            let wants_sounds = PlaybackSettings::wants_sounds();
            let hides = Bind::new(move || hides_sounds.get() && !PlaybackSettings::wants_sounds(), move |on| hides_sounds.set(on));
            els![
                card(els![row_line(tr!("Anime")).value(if now_differs { tr!("A look of their own") } else { tr!("Like the others") }).button(|| follow(SettingsStep::AnimeSubtitles))]),
                card(ruled([
                    switch_line(fits.bind(), line_words(tr!("Fit their timing to the film"), tr!("An AI on this device listens to the film, and moves each line from add-ons and files to where it’s spoken."))),
                    switch_line(hides, line_words(tr!("Hide sounds and names"), tr!("Leaves only what is said, where subtitles also describe sounds.")))
                        .disabled(wants_sounds).opacity(if wants_sounds { 0.5 } else { 1.0 }),
                ])),
            ]
        });

        NamedPage { go_back: self.go_back.clone(), ..NamedPage::new(if is_anime { tr!("Subtitles for anime") } else { tr!("Subtitles") }, els![
            anime_switch,
            look_part,
            below,
        ]) }.el()
            .on_change(now_differs, move |_, on| {
                if !is_anime { return }
                SubtitleSettings::set_anime_differs(*on);
                look.set(SubtitleSettings::look(true));
            })
            .on_change(now_look, move |_, next| { if !is_anime || differs.peek() { SubtitleSettings::keep(next, is_anime) } })
            // The pages behind this one change these too.
            .on_appear(move || {
                look.set(SubtitleSettings::look(is_anime));
                differs.set(SubtitleSettings::anime_differs());
            })
    }
}

fn look_lines(is_anime: bool, now: &SubtitleLook, look: State<SubtitleLook>) -> El {
    let place = *now.place(false);
    let mut rows = vec![
        step_line(tr!("Size"), place.size_words(), move |by| look.update(|one| one.change(false, |p| p.grow(by)))).pad_x(14.0).pad_y(5.0),
        step_line(tr!("Height"), place.height_words(), move |by| look.update(|one| one.change(false, |p| {
            if p.is_free() { p.step(0.0, -2.0 * by, false) } else { p.up += (by * 5.0) as i64 }
        }))).pad_x(14.0).pad_y(5.0),
        step_line(tr!("Left or right"), place.side_words(), move |by| look.update(|one| one.change(false, |p| {
            if p.is_free() { p.step(2.0 * by, 0.0, false) } else { p.side += (by * 5.0) as i64 }
        }))).pad_x(14.0).pad_y(5.0),
    ];
    if place.is_free() {
        rows.push(step_line(tr!("Width"), place.wide_words(), move |by| look.update(|one| one.change(false, |p| p.widen(by, false)))).pad_x(14.0).pad_y(5.0));
        rows.push(row_line(tr!("Back to the usual place")).opens(false).button(move || look.update(|one| one.change(false, |p| {
            *p = pplay_logic::player::look::SubtitlePlace { scale: p.scale, ..Default::default() };
        }))));
    }
    rows.push(row_line(tr!("Letters and colours")).value(now.font.clone().unwrap_or_else(|| if now.own.is_none() { tr!("Usual") } else { tr!("Changed") }))
        .button(move || follow(if is_anime { SettingsStep::AnimeLetters } else { SettingsStep::Letters })));
    rows.push(step_line(tr!("Brightness over HDR"), dates::percent(now.brightness), move |by| look.update(|one| {
        one.brightness = (one.brightness + by * 0.1).clamp(*SubtitleLook::BRIGHTNESSES.start(), *SubtitleLook::BRIGHTNESSES.end());
    })).pad_x(14.0).pad_y(5.0));

    let styled = now.styled.unwrap_or(StyledSubtitles::Own);
    let styled_bind = Bind::new(move || look.with(|one| one.styled.unwrap_or(StyledSubtitles::Own)), move |next| look.update(|one| one.styled = Some(next)));
    vstack(20.0, els![
        vstack(13.0, els![
            subtitle_preview(now.clone()).in_margins(),
            style_tiles(now.style, 74.0, move |style| look.update(|one| one.choose(style))).max_width_at(560.0, H::Leading).in_margins(),
        ]).align(H::Leading),
        vstack(13.0, els![
            card(ruled(rows)),
            remark(tr!("Some films bring subtitles as pictures. Those only change their size and place.")),
        ]).align(H::Leading),
        vstack(13.0, els![
            card(els![choice_line(tr!("Styled subtitles"), None, StyledSubtitles::ALL.to_vec(), styled_bind, |one| one.name())]),
            remark(tr!("Anime often has them. %@", styled.about())),
        ]).align(H::Leading),
    ]).align(H::Leading)
}

/// Not a real film, only as dark and as light as one.
pub(super) fn subtitle_preview(look: SubtitleLook) -> El {
    part(move |cx| {
        let theme = cx.theme();
        let look = look.clone();
        let colors = [colour("24343F"), colour("7D8C8E"), colour("2A2622")].map(Color::from);
        geometry(move |room, _| {
            let place = *look.place(false);
            let height = room.size.h;
            let up = height * (pplay_logic::player::look::SubtitlePlace::REST - place.rest(false, 0)) as f64 / 100.0;
            let usual = SubtitleSpot::Foot { x: (0.5 + place.aside(false)) * room.size.w, y: height - 6.0_f64.max(height * 0.07 + up) };
            let spot = match (place.x, place.y) { (Some(x), Some(y)) => SubtitleSpot::Share { x, y }, _ => usual };
            SubtitleBlock { look: look.clone(), screen: room.size, picture: height * 1.25, scale: place.scale, wide: place.wide, spot, around: None, tell: Rc::new(|_, _| {}) }.el()
        }).aspect_ratio(16.0 / 9.0, true).max_width_at(560.0, H::Leading)
            .back(linear(&colors, Unit::TOP_LEADING, Unit::BOTTOM_TRAILING), Shape::rounded(theme.still_corner))
            .clip_shape(Shape::rounded(theme.still_corner)).accessibility_hidden(true)
    })
}
