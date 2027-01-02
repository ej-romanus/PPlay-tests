//! From Play until the first picture.

use pplay_logic::player::PlayerModel;
use pplay_logic::player::controls::PlayerWords;

use crate::player::{FILM_MUTED, FilmBackdrop, RING, film_button, film_ring, film_title_bar, notice_other, player_space};
use crate::prelude::*;

/// The artwork with the title, and what happens now.
pub struct OpeningView {
    pub about: FilmAbout,
    /// What happens now, such as "Opening 4K Dolby Vision from Home Cloud".
    pub note: String,
    /// Only the artwork, for a film that is there in a moment. Words would just flash.
    pub is_quiet: bool,
    pub on_close: Act,
    /// What else can be done while it takes long.
    pub ways: Vec<El>,
}

impl View for OpeningView {
    fn body(&self, cx: &mut Cx) -> El {
        let (theme, about) = (cx.theme(), &self.about);
        let content = vstack(14.0, els![
            TitleName::new(about.title.clone(), about.logo.clone(), 44.0, 340.0).centred(true).el().fg(theme.hero_text),
            about.detail.clone().map(|detail| text(detail).lettering(16.0, Regular).fg(FILM_MUTED)),
            film_ring(RING.0, RING.1).pad_top(12.0).pad_bottom(2.0).accessibility_hidden(true),
            text(self.note.clone()).lettering(15.0, Regular).monospaced_digit().fg(FILM_MUTED),
            self.ways.clone(),
        ]).opacity(if self.is_quiet { 0.0 } else { 1.0 }).accessibility_hidden(self.is_quiet).allows_hit_testing(!self.is_quiet);
        FilmBackdrop { about: about.clone(), on_close: self.on_close.clone(), content }.el()
    }
}

/// The same for a film that a player is opening. For a torrent it also says how many people send it, and how fast.
pub struct FilmOpening {
    pub model: Rc<PlayerModel>,
    pub about: FilmAbout,
    /// It was opened ahead, so it is there in a moment.
    pub is_quiet: bool,
    /// What became of the source before.
    pub before: Option<String>,
    pub on_other_source: Option<Act>,
    pub on_close: Act,
}

static TOLD_ABOUT_SHARING: KeptSetting<bool> = KeptSetting::new("ToldAboutSharing", false);

impl FilmOpening {
    fn note(&self) -> String {
        let opening = self.before.iter().cloned().chain([PlayerWords::opening(self.about.source.as_deref())]).collect::<Vec<_>>().join("\n");
        if self.model.item.with(|item| item.magnet.is_none()) { return opening }
        let words = self.model.activity.with(|activity| activity.as_ref().map(|activity| activity.words.clone()));
        opening + "\n" + &words.unwrap_or_else(|| tr!("Looking for people who share this"))
    }
}

impl View for FilmOpening {
    fn body(&self, cx: &mut Cx) -> El {
        let (model, is_slow, is_quiet) = (self.model.clone(), cx.state(|| false), self.is_quiet);
        // Decided once, so that it stays for as long as this one opens.
        let tells_about_sharing = cx.state(|| !TOLD_ABOUT_SHARING.get());
        let is_torrent = model.item.with(|item| item.magnet.is_some());
        let (chooses, other) = (model.clone(), self.on_other_source.clone());
        // A torrent that nobody sends never fails.
        let ways = els![
            hstack(10.0, els![
                other.filter(|_| is_slow.get()).map(|other| notice_other(tr!("Try another source"), move || other())),
                (model.videos.with(Vec::len) > 1).then(|| notice_other(tr!("Choose another video"), move || chooses.set_chooses_video(true))),
            ]).pad_top(8.0),
            (tells_about_sharing.get() && is_torrent).then(|| {
                text(tr!("This comes from other people’s devices, and yours can send parts of it on. They can see your internet address meanwhile."))
                    .lettering(14.0, Regular).fg(FILM_MUTED).text_align(H::Center).max_width(420.0).on_appear(move || if !is_quiet { TOLD_ABOUT_SHARING.set(true) })
            }),
        ];
        OpeningView { about: self.about.clone(), note: self.note(), is_quiet, on_close: self.on_close.clone(), ways }.el()
            .on_change_initial(self.before.clone(), |_, before| if let Some(before) = before { announce(before) })
            .task(move || async move { seconds(10.0).await; is_slow.set(true) })
            .task_id(is_torrent, move || {
                let model = model.clone();
                async move { while is_torrent { model.refresh_activity().await; seconds(1.0).await } }
            })
    }
}

/// Between two films there is only black for a moment. If the next one takes longer, there is a sign of it, and a way out.
pub struct NextOnItsWay { pub on_close: Act }

impl View for NextOnItsWay {
    fn body(&self, cx: &mut Cx) -> El {
        let (is_slow, on_close) = (cx.state(|| false), self.on_close.clone());
        player_space(move |layout, _| {
            let on_close = on_close.clone();
            zstack(els![
                film_title_bar(),
                is_slow.get().then(|| film_ring(RING.0, RING.1)),
                is_slow.get().then(|| film_button(tr!("Close"), Icon::Close, &layout, move || on_close()).fg(Tone::WHITE)
                    .pad_trailing(layout.side() - 6.0).pad_top(layout.top()).fill_all(Align::TOP_TRAILING)),
            ])
        }).task(move || async move { seconds(2.0).await; is_slow.set(true) })
    }
}
