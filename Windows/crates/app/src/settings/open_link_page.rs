//! Plays a web address or a magnet link, and keeps the last ones.

use pplay_logic::open::{FilmFile, RecentLink, RecentLinks};
use pplay_logic::player::{Clock, LinkParser};
use pplay_logic::settings::AddonLinks;
use pplay_logic::torrents::Magnet;
use pplay_window::FileWish;

use crate::prelude::*;
use crate::shell::{PlaysLinks, item_for, play_file};

/// Plays a web address or a magnet link, and keeps the last ones.
pub struct OpenLinkPage { pub go_back: Option<Act> }

impl View for OpenLinkPage {
    fn body(&self, cx: &mut Cx) -> El {
        let (theme, typed, recents) = (cx.theme(), cx.state(String::new), RecentLinks::shared());
        let raw = typed.get();
        let is_addon = AddonLinks::are_in(&raw);
        let parsed_magnet = Magnet::read(&raw);
        let can_open = is_addon || LinkParser::url(&raw).is_some() || parsed_magnet.is_ok();
        let note = if raw.is_empty() {
            None
        } else if is_addon {
            Some(tr!("This is an add-on. PPlay looks at it first, and adds it when you say so."))
        } else if !Magnet::is_link(&raw) {
            (!can_open).then(|| tr!("Enter a web address that starts with http or https, or a magnet link."))
        } else {
            match parsed_magnet {
                Ok(_) => Some(pplay_torrents::TorrentStats::warning()),
                Err(problem) => Some(problem.to_string()),
            }
        };

        let open: Act = Rc::new(move || {
            let link = typed.peek();
            if AddonLinks::are_in(&link) {
                typed.set(String::new());
                return Places::shared().add_addon(Some(link));
            }
            let Some(item) = item_for(&link) else { return };
            typed.set(String::new());
            Stage::shared().play_item_from(item);
        });
        let (submit, press) = (open.clone(), open);

        let form = vstack(12.0, els![
            text_field(typed.bind(), "https://").prompt_color(theme.muted.into()).tint(theme.accent.into()).on_submit(move || submit()).el()
                .accessibility_label(tr!("Video link")).boxed(),
            note.map(|words| text(words).lettering(14.0, Regular).line_spacing(2.0).fg(theme.muted).fixed(false, true)),
            ThemeButton::new(ButtonLook::Main).fills().button(move || press(), if is_addon { text(tr!("Look at it")) } else { caption(tr!("Play"), Icon::Play, 20.0) })
                .disabled(!can_open),
        ]).align(H::Leading).in_margins();

        let pick_file = card(els![row_line(tr!("Choose a film on this computer")).icon(Icon::Film).button(|| {
            let Some(window) = MainWindow::shared().window() else { return };
            let wish = FileWish { title: tr!("Open File…"), kinds: vec![(tr!("Films"), FilmFile::endings().into_iter().map(str::to_owned).collect())], ..FileWish::default() };
            let asked = pplay_window::ask_for_files(&window, wish);
            spawn(async move { if let Some(file) = asked.await.into_iter().next() { play_file(file) } });
        })]);

        let links = recents.links();
        let recent_section = (!links.is_empty()).then(|| {
            els![
                row_head(tr!("Recent")).el().pad_top(10.0),
                card(ruled(links.iter().cloned().map(|link| { let id = link.url.to_string(); recent_line(link).id(id) }))),
            ]
        });

        NamedPage { go_back: self.go_back.clone(), ..NamedPage::new(tr!("Open a link or file"), els![form, pick_file, recent_section]) }.el()
            .on_change_initial(Places::shared().bad_link.get(), move |_, bad| {
                if let Some(link) = bad.clone() {
                    Places::shared().bad_link.set(None);
                    typed.set(link);
                }
            })
    }
}

fn recent_line(link: RecentLink) -> El {
    let source = if link.magnet.is_some() {
        tr!("Magnet link")
    } else if link.url.scheme() == "file" {
        tr!("On this device")
    } else {
        link.url.host_str().unwrap_or_default().to_owned()
    };
    let detail = if link.duration > 0.0 {
        tr!("%@, %@ of %@", source, Clock::text(link.position), Clock::text(link.duration))
    } else {
        source
    };
    let (play_link, remove_url, title, remove_title) = (link.clone(), link.url.clone(), link.title.clone(), link.title.clone());
    part(move |cx| {
        let theme = cx.theme();
        let (play_link, remove_url) = (play_link.clone(), remove_url.clone());
        hstack(0.0, els![
            vstack(3.0, els![
                text(title.as_str()).lettering(16.0, Medium).fg(theme.text).line_limit(2),
                text(detail.as_str()).lettering(14.0, Regular).fg(theme.muted).line_limit(2).monospaced_digit(),
            ]).align(H::Leading).text_align(H::Leading).pad_leading(14.0).pad_y(10.0)
                .flex(Flexible { max_w: Some(INF), min_h: Some(62.0), align: Align::LEADING, ..flexible() })
                .content_shape(Shape::RECT)
                .press_button(move || {
                    if play_link.url.scheme() == "file" {
                        if let Ok(path) = play_link.url.to_file_path() { play_file(path) }
                    } else {
                        let recents = RecentLinks::shared();
                        let item = match play_link.magnet.clone() {
                            Some(magnet) => recents.open_magnet(magnet),
                            None => recents.open(&play_link.url),
                        };
                        Stage::shared().play_item_from(item);
                    }
                }),
            icon_button(tr!("Remove %@", remove_title), Icon::Close, 18.0, move || RecentLinks::shared().remove(&remove_url)).fg(theme.muted).pad_trailing(4.0),
        ])
    })
}
