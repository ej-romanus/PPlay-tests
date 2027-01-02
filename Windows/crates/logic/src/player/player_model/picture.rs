//! How the film looks and sounds.

use super::*;
use crate::player::controls::PlayerWords;
use crate::player::look::{HDRGlow, HDRLift, KnownTitle, PictureDisplay, PictureLoad, PicturePreset, PictureSettings, PictureShape, Shaders, SoundLook, Surroundings, TrialFilm, engine};
use crate::player::{Film, FilmLabels};

impl PlayerModel {
    /// The sound goes to other headphones or speakers.
    pub fn sound_moved(&self) {
        self.look_at_output();
        self.with_backend(|backend| backend.sound_moved());
    }

    /// Every output keeps its own settings, so headphones don't change the speakers.
    pub fn look_at_output(&self) {
        let next = device().sound_output();
        if next == self.sound_output.peek() { return }
        self.sound_output.set(next);
        let look = SoundSettings::look(next);
        self.with_backend(|backend| backend.set_sound(&look));
        self.choices.update(|choices| choices.sound = look);
    }

    pub fn set_sound(&self, look: SoundLook) {
        SoundSettings::keep(&look, self.sound_output.peek());
        self.with_backend(|backend| backend.set_sound(&look));
        self.choices.update(|choices| choices.sound = look);
    }

    // Picture

    pub fn set_picture(&self, look: PictureLook) {
        self.wishes.keep_soon(look.clone());
        self.with_backend(|backend| backend.set_picture(&look));
        self.choices.update(|choices| choices.picture = look);
    }

    pub fn change_picture(&self, change: impl FnOnce(&mut PictureLook)) {
        let mut look = self.look_now();
        change(&mut look);
        self.set_picture(look);
    }

    fn look_now(&self) -> PictureLook { self.choices.peek_with(|choices| choices.picture.clone()) }

    /// Shows the film in another way without keeping that, or as it was chosen again with `None`.
    pub fn try_picture(&self, look: Option<&PictureLook>) {
        let chosen = self.look_now();
        self.with_backend(|backend| backend.set_picture(look.unwrap_or(&chosen)));
    }

    /// As far as `refresh_info()` has found out.
    pub fn is_in_4k(&self) -> bool {
        self.info.with(|info| info.as_ref().is_some_and(|info| FilmLabels::all(info.rows.iter().map(|row| (row.name.as_str(), row.value.as_str())), None).iter().any(|label| label.text == "4K" || label.text == "8K")))
    }

    fn film_now(&self) -> Option<Film> { self.backend()?.film() }

    /// What this film gets, if it is an ordinary one.
    pub fn lift(&self) -> HDRLift {
        if !self.can_lift() { return HDRLift::Off }
        self.choices.with(|choices| choices.picture.lifted(Surroundings::now().saves_power))
    }

    /// How far it goes then.
    pub fn glow(&self) -> HDRGlow { self.choices.with(|choices| choices.picture.glow).unwrap_or_else(PictureSettings::glow) }

    /// Whether there is something to choose: an ordinary film, on a screen that can do more.
    pub fn can_lift(&self) -> bool {
        !self.is_hdr() && self.picture_state.with(|state| *state != PictureState::LeftAlone { hdr: true }) && PictureDisplay::shows_hdr()
    }

    /// Whether the contrast can be chosen: an ordinary film. The way of releases brings its own.
    pub fn has_rooms(&self) -> bool { !self.is_hdr() && !self.is_turned() && self.lift() != HDRLift::Release }

    /// Whether grain can be added. What is drawn never had any.
    pub fn has_grain(&self) -> bool { !self.is_hdr() && !self.is_turned() && !self.is_anime() && self.wishes.now().is_drawn != Some(true) }

    /// The choice for this title becomes the one for all ordinary films.
    /// - Returns: what to say about it, in the panel where it was pressed.
    pub fn use_lift_for_all(&self) -> String {
        let mut look = self.look_now();
        if let Some(lift) = look.lift.take() { PictureSettings::set_lift(lift) }
        self.set_picture(look);
        if PictureSettings::lift() == HDRLift::Off { tr!("Ordinary films show without HDR now.") } else { tr!("Every ordinary film shows in HDR now.") }
    }

    /// How far this title goes in HDR counts for all ordinary films.
    pub fn use_glow_for_all(&self) -> String {
        let mut look = self.look_now();
        if let Some(glow) = look.glow.take() { PictureSettings::set_glow(glow) }
        self.set_picture(look);
        if PictureSettings::glow().is_plain() { tr!("HDR is as bright as PPlay makes it now, for every film.") } else { tr!("Every ordinary film goes that far in HDR now.") }
    }

    /// What kind of film it is, which nobody knew when it opened.
    pub(super) fn learned(&self) {
        self.with_backend(|backend| backend.picture_settings_changed());
        if !self.has_read_settings.get() { return }
        let look = SubtitleSettings::look(self.is_anime());
        if self.choices.peek_with(|choices| choices.subtitle_look == look) { return }
        self.with_backend(|backend| backend.set_subtitle_look(&look));
        self.choices.update(|choices| choices.subtitle_look = look);
    }

    pub fn is_anime(&self) -> bool { self.wishes.now().is_anime == Some(true) }

    /// Whether the look of subtitles counts for anime alone here.
    pub fn has_anime_subtitles(&self) -> bool { self.is_anime() && SubtitleSettings::anime_differs() }

    pub fn show_original(&self, on: bool) { self.with_backend(|backend| backend.show_original(on)) }

    /// The film without its shaders, for three seconds.
    pub fn show_original_briefly(&self) {
        self.briefly.cancel();
        self.show_original(true);
        let me = self.me.clone();
        self.briefly.start(async move {
            exec::seconds(3.0).await;
            if let Some(model) = me.upgrade() { model.show_original(false) }
        });
    }

    pub fn can_split(&self) -> bool { self.asks_backend(|backend| backend.can_split()) }

    /// Shows the film as it was made left of that part of the view, or ends that with `None`.
    pub fn set_split(&self, place: Option<f64>) {
        let place = place.map(|place| place.clamp(0.02, 0.98));
        self.split.set(place);
        self.with_backend(|backend| backend.set_split(place));
    }

    /// Ask now and then, because nothing says when it changes.
    pub fn picture_load(&self) -> Option<PictureLoad> { self.backend()?.picture_load() }
    pub fn held(&self) -> Option<String> { self.backend()?.held() }

    /// Which panel lies over the film from now on, or none. A notice counts from when it can be seen, and the log can say where pictures came late.
    pub fn laid_over(&self, panel: Option<&str>) {
        self.note_late(Some(&panel.map_or_else(|| "without a panel".to_owned(), |panel| format!("under {panel}"))));
        let was_covered = self.is_covered.replace(panel.is_some());
        if !was_covered || panel.is_some() || self.notice.peek_with(Option::is_none) { return }
        // Much later it may no longer be true.
        if since(Some(self.said_at.get())).is_some_and(|age| age < Duration::from_secs(20)) { self.end_notice_soon() } else { self.end_notice() }
    }

    pub(super) fn note_late(&self, next: Option<&str>) {
        let words = self.late_pictures.borrow_mut().begins(next, self.picture_load().as_ref(), pplay_base::Date::now());
        if let Some(words) = words { PlayerLog::note(&words) }
    }

    /// What is done to the picture in a word or two, and how that goes. `None` for nothing.
    pub fn picture_name(&self) -> Option<String> {
        if let Some(name) = self.picture_now().short(self.is_anime()) { return Some(name) }
        if self.lift() != HDRLift::Off { return Some("HDR".into()) }
        self.choices.with(|choices| {
            let look = &choices.picture;
            if !look.colours.are_plain() { return Some(tr!("Colours")) }
            if look.reduces_noise { Some(tr!("Less noise")) } else { (look.shape != PictureShape::Own).then(|| look.shape.name()) }
        })
    }

    /// What the button for the picture says.
    pub fn picture_words(&self) -> String { self.picture_name().unwrap_or_else(|| self.choices.with(|choices| PlayerWords::picture(&choices.picture))) }

    pub fn is_hdr(&self) -> bool { self.film_now().is_some_and(|film| film.is_hdr()) }
    pub fn is_dolby_vision(&self) -> bool { self.film_now().is_some_and(|film| film.dolby_profile > 0) }
    /// Stored on its side, so its own picture shows and nothing that has to be drawn is offered.
    pub fn is_turned(&self) -> bool { self.film_now().is_some_and(|film| film.is_turned) }

    /// Whether this film can get pictures between its own.
    pub fn can_smooth_motion(&self) -> bool {
        let Some(film) = self.film_now() else { return true };
        !film.is_hdr() && !film.is_turned && engine().can(Shaders::BETWEEN_PICTURES, film.width, film.height, film.bits)
    }

    /// Asks the look what it offers for a title of this kind.
    fn offers_upscaling(&self, look: &PictureLook) -> bool {
        let wish = self.wishes.now();
        look.offers_upscaling(KnownTitle { is_anime: wish.is_anime, is_drawn: wish.is_drawn, imdb: wish.imdb.as_deref() })
    }

    /// Whether PPlay's network for anime can enlarge this film. A cartoon only gets it if the viewer wants that.
    pub fn can_upscale_anime(&self) -> bool {
        self.choices.with(|choices| self.offers_upscaling(&choices.picture)) && self.film_now().is_some_and(Shaders::can_upscale_anime)
    }
    /// Whether it does that now. It doesn't where a film is shown at almost its own size, or where the device has no time for it.
    pub fn upscales_anime(&self) -> bool { self.can_upscale_anime() && self.asks_backend(|backend| backend.upscales_anime()) }
    /// Whether "Smoother motion" gives way, to that or because it is too much by itself. Nobody is told when that changes.
    pub fn leaves_out_betweens(&self) -> bool { self.asks_backend(|backend| backend.leaves_out_betweens()) }
    /// What is done to the picture, without what has given way since that was said.
    pub fn picture_now(&self) -> PictureState {
        if self.leaves_out_betweens() { self.picture_state.with(PictureState::leaving_out_betweens) } else { self.picture_state.get() }
    }

    /// For anime that counts for all of it, for a cartoon for this one.
    pub fn set_upscaling(&self, on: bool) {
        let (before, is_anime) = (self.look_now(), self.is_anime());
        let mut look = before.clone();
        if is_anime { PictureSettings::ANIME.set(on) }
        look.upscales = if is_anime || !on { None } else { Some(true) };
        // Without that, only the switch itself said that it is drawn, and would be gone.
        if !on && !self.offers_upscaling(&look) { look.upscales = Some(false) }
        if look != before { self.set_picture(look) } else { self.picture_settings_changed() }
    }

    /// The preset or the shaders of this film become the usual ones.
    pub fn use_picture_for_all(&self) -> Option<String> {
        let mut look = self.look_now();
        let preset = look.preset.take()?;
        let shaders = look.shaders.take();
        if let Some(shaders) = shaders.filter(|_| preset == PicturePreset::Own) { PictureSettings::set_shaders(shaders) }
        PictureSettings::PRESET.set(preset);
        self.set_picture(look);
        Some(if preset == PicturePreset::Own { tr!("Every film gets these shaders now.") } else { tr!("Every film starts with %@ now.", preset.name()) })
    }

    /// All of the shaders although the film may stutter, or lighter ones again when it is too much.
    pub fn ease_off(&self, on: bool) {
        PictureSettings::set_eases_off(on);
        self.picture_settings_changed();
    }

    /// Something on the Picture page of Settings, which can also be changed in the player.
    pub fn picture_settings_changed(&self) { self.with_backend(|backend| backend.picture_settings_changed()) }

    /// Windows started its graphics or its sound afresh, and what the player had there is gone.
    pub fn media_restarted(&self) {
        if !(self.is_opening() || self.is_ready_now()) || self.is_finding.get() || self.asleep.get() || !self.is_started() { return }
        if self.away.get() && self.plays() { self.hold() }
        self.take(Some((self.make)()));
        self.open();
    }
}

/// The test of Anime4K's sizes works on the film that plays.
impl TrialFilm for PlayerModel {
    fn picture(&self) -> PictureLook { self.choices.peek_with(|choices| choices.picture.clone()) }
    fn set_picture(&self, look: PictureLook) { PlayerModel::set_picture(self, look) }
    fn try_picture(&self, look: Option<PictureLook>) { PlayerModel::try_picture(self, look.as_ref()) }
    fn picture_state(&self) -> PictureState { self.picture_state.peek() }
    fn picture_load(&self) -> Option<PictureLoad> { PlayerModel::picture_load(self) }
    fn refresh_info(&self) { PlayerModel::refresh_info(self) }
    fn is_ready(&self) -> bool { self.is_ready_now() }
    fn is_paused(&self) -> bool { self.paused.peek() }
    fn resume(&self) { PlayerModel::resume(self) }
    fn is_buffering(&self) -> bool { self.buffering.peek() }
    fn is_in_4k(&self) -> bool { PlayerModel::is_in_4k(self) }
    fn is_anime(&self) -> bool { PlayerModel::is_anime(self) }
    fn upscales_anime(&self) -> bool { PlayerModel::upscales_anime(self) }
}
