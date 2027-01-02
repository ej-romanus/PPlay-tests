//! The page of Settings for the profile on Letterboxd, and the sheet for signing in or bringing in an export file.

use pplay_base::net::{self, Ask, Cache};
use pplay_logic::letterboxd::{Letterboxd, LetterboxdPage as PageLogic, LetterboxdProfile, LetterboxdWords, Purpose};
use pplay_window::FileWish;

use crate::account::portrait;
use crate::prelude::*;
use crate::shell::follow;

/// The page of Settings for the profile on Letterboxd.
pub struct LetterboxdPage { pub go_back: Option<Act> }

impl View for LetterboxdPage {
    fn body(&self, cx: &mut Cx) -> El {
        let (letterboxd, visit, asks_out) = (Letterboxd::shared(), cx.state(|| None::<Purpose>), cx.state(|| false));
        let profile = letterboxd.profile();
        let content = match profile.clone() {
            Some(profile) => signed_in(profile, visit, asks_out),
            None => signed_out(visit),
        };
        let is_open = Bind::new(move || visit.with(Option::is_some), move |on| if !on { visit.set(None) });
        NamedPage { go_back: self.go_back.clone(), ..NamedPage::new("Letterboxd", els![content, remark(tr!("PPlay isn’t made or endorsed by Letterboxd."))]) }.el()
            .grown_sheet(is_open, size(540.0, 0.0), move || {
                let purpose = visit.peek().unwrap_or(Purpose::SignIn);
                LetterboxdSheetView { purpose, close: Rc::new(move || visit.set(None)) }.el()
            })
            .dialog(asks_out.bind(), || Dialog::new(tr!("Sign out of Letterboxd?")).message(tr!("Your name, picture and films leave this device. Nothing changes on Letterboxd."))
                .button(tr!("Sign out"), ButtonRole::Destructive, || { spawn(async { Letterboxd::shared().sign_out().await }); })
                .button(tr!("Cancel"), ButtonRole::Cancel, || {}))
            .task_id(profile.map(|one| one.username), || async { Letterboxd::shared().refresh(false).await })
    }
}

fn signed_out(visit: State<Option<Purpose>>) -> Vec<El> {
    els![
        text(tr!("Sign in to see your own ratings on film pages, to rate and review from there, and to have your picture in the corner that leads to Settings."))
            .lettering(16.0, Regular).line_spacing(2.0).fixed(false, true).in_margins(),
        ThemeButton::new(ButtonLook::Main).height(50.0).fills().button(move || visit.set(Some(Purpose::SignIn)), text(tr!("Sign in to Letterboxd"))).in_margins(),
        remark(tr!("You sign in on Letterboxd’s own page. PPlay doesn’t read your password, and takes your name, your picture and the films you watched and rated.")),
    ]
}

fn signed_in(profile: LetterboxdProfile, visit: State<Option<Purpose>>, asks_out: State<bool>) -> Vec<El> {
    let films = Letterboxd::shared().films();
    let (count, brought_in) = (films.diary.films().len(), films.diary.brought_in);
    let brings_in = PageLogic::brings_in(&films.diary);
    let head = part(move |cx| {
        let theme = cx.theme();
        hstack(14.0, els![
            portrait(60.0, theme.selected, theme.ink),
            vstack(2.0, els![
                text(profile.name.as_str()).lettering(18.0, Bold),
                (profile.name != profile.username).then(|| text(profile.username.as_str()).lettering(15.0, Regular).fg(theme.muted)),
            ]).align(H::Leading).fixed(false, true),
            spacer(0.0),
        ]).padding(14.0).says(Says { is_whole: true, ..Says::default() })
    });
    let sign_out = part(move |cx| {
        ThemeButton::new(ButtonLook::Quiet).fills().button(move || asks_out.set(true), text(tr!("Sign out of Letterboxd")).fg(cx.theme().ink)).in_margins()
    });
    let open_profile = Letterboxd::shared().profile().and_then(|one| one.page());
    els![
        card(els![
            head,
            rule(),
            row_line(tr!("Open your profile")).icon(Icon::User).button(move || if let Some(page) = &open_profile { open_url(page) }),
        ]),
        remark(tr!("When you change your name or picture on Letterboxd, open your profile here once, and PPlay has the new one.")),
        card(ruled([
            (count > 0).then(|| row_line(tr!("Your films")).icon(Icon::Film).value(pplay_base::dates::number(count as f64)).button(|| follow(SettingsStep::LetterboxdFilms))),
            Some(row_line(brings_in).icon(Icon::Down).button(move || visit.set(Some(Purpose::BringIn)))),
        ].into_iter().flatten())),
        remark(LetterboxdWords::films(brought_in)),
        sign_out,
    ]
}

/// A page of Letterboxd's own, opened in the viewer's browser when there is no sheet on screen.
pub struct LetterboxdSheet { pub purpose: Purpose }

impl LetterboxdSheet {
    pub fn open(self) {
        let target = match &self.purpose {
            Purpose::SignIn => Url::parse("https://letterboxd.com/sign-in/").ok(),
            Purpose::Look => Letterboxd::shared().profile().and_then(|one| one.page()),
            Purpose::BringIn => Url::parse("https://letterboxd.com/settings/data/").ok(),
            Purpose::Film(film) => film.page(),
            Purpose::Lists(words) => pplay_logic::lists::ListWords::letterboxd_search(words),
        };
        if let Some(page) = target { open_url(&page) }
    }
}

struct LetterboxdSheetView { purpose: Purpose, close: Act }

impl View for LetterboxdSheetView {
    fn body(&self, cx: &mut Cx) -> El {
        let theme = cx.theme();
        let close = self.close.clone();
        let head = hstack(12.0, els![
            text(PageLogic::name(&self.purpose)).lettering(19.0, Bold).line_limit(1).minimum_scale_factor(0.7).says(Says { role: Some(Role::Heading), ..Says::default() }),
            spacer(8.0),
            icon_button(tr!("Close"), Icon::Close, 22.0, move || close()).back(theme.surface, Shape::Circle),
        ]);
        let body = match self.purpose {
            Purpose::BringIn => bring_in_body(cx, self.close.clone()),
            _ => sign_in_body(cx, self.close.clone()),
        };
        vstack(16.0, els![head, body]).align(H::Leading).padding(22.0).fg(theme.text).back(theme.sheet, Shape::rounded(theme.still_corner))
    }
}

fn sign_in_body(cx: &mut Cx, close: Act) -> El {
    let (theme, typed, busy, problem) = (cx.theme(), cx.state(String::new), cx.state(|| false), cx.state(|| None::<String>));
    let submit: Act = Rc::new(move || {
        let raw = typed.peek();
        let Some(username) = parse_username(&raw) else { return problem.set(Some(tr!("No profile with that name was found."))) };
        busy.set(true);
        problem.set(None);
        let close = close.clone();
        spawn(async move {
            match fetch_profile(&username).await {
                Some((profile, picture)) => {
                    Letterboxd::shared().keep(profile, picture).await;
                    Letterboxd::shared().refresh(true).await;
                    busy.set(false);
                    close();
                }
                None => {
                    busy.set(false);
                    problem.set(Some(tr!("No profile with that name was found.")));
                }
            }
        });
    });
    let (enter, save) = (submit.clone(), submit);
    vstack(14.0, els![
        text(tr!("Enter your Letterboxd username, or the link to your profile.")).lettering(15.0, Regular).line_spacing(2.0).fg(theme.muted).fixed(false, true),
        text_field(typed.bind(), tr!("Your Letterboxd username")).prompt_color(theme.muted.into()).tint(theme.accent.into()).on_submit(move || enter()).el().boxed(),
        problem.get().map(|words| text(words).lettering(14.0, Medium).fg(theme.danger()).fixed(false, true)),
        ThemeButton::new(ButtonLook::Main).height(50.0).fills().button(move || save(), text(tr!("Continue"))).disabled(busy.get() || parse_username(&typed.get()).is_none()),
        ThemeButton::new(ButtonLook::Quiet).height(46.0).fills().button(|| open_link("https://letterboxd.com/sign-in/"), text(tr!("Open Letterboxd in the browser"))),
    ]).align(H::Leading)
}

fn bring_in_body(cx: &mut Cx, close: Act) -> El {
    let (theme, busy, problem) = (cx.theme(), cx.state(|| false), cx.state(|| None::<String>));
    let pick = move || {
        let Some(window) = MainWindow::shared().window() else { return };
        let wish = FileWish { title: tr!("Bring in all your films"), kinds: vec![("ZIP".into(), vec!["zip".into()])], ..FileWish::default() };
        let asked = pplay_window::ask_for_files(&window, wish);
        let close = close.clone();
        spawn(async move {
            let Some(file) = asked.await.into_iter().next() else { return };
            busy.set(true);
            problem.set(None);
            let data = blocking(move || std::fs::metadata(&file).ok().filter(|meta| meta.len() <= (64 << 20)).and_then(|_| std::fs::read(&file).ok())).await;
            let ok = match data { Some(data) => Letterboxd::shared().bring_in(data).await, None => false };
            busy.set(false);
            if ok { close() } else { problem.set(Some(tr!("The file from Letterboxd didn’t arrive, or it wasn’t the one with your films."))) }
        });
    };
    vstack(14.0, els![
        text(tr!("Click Export your data on Letterboxd, then choose the .zip file it downloads.")).lettering(15.0, Regular).line_spacing(2.0).fg(theme.muted).fixed(false, true),
        problem.get().map(|words| text(words).lettering(14.0, Medium).fg(theme.danger()).fixed(false, true)),
        ThemeButton::new(ButtonLook::Main).height(50.0).fills().button(|| open_link("https://letterboxd.com/settings/data/"), text(tr!("Open Letterboxd in the browser"))),
        ThemeButton::new(ButtonLook::Quiet).height(50.0).fills().button(pick, text(if busy.get() { tr!("Bringing in your films") } else { tr!("Choose the exported .zip file") })).disabled(busy.get()),
    ]).align(H::Leading)
}

fn parse_username(raw: &str) -> Option<String> {
    let text = raw.trim().trim_start_matches('@');
    let candidate = if let Ok(url) = Url::parse(text) {
        url.path_segments()?.find(|part| !part.is_empty())?.to_owned()
    } else {
        text.trim_matches('/').to_owned()
    };
    LetterboxdProfile::is_username(&candidate).then_some(candidate)
}

async fn fetch_profile(username: &str) -> Option<(LetterboxdProfile, Option<Vec<u8>>)> {
    let page = LetterboxdProfile::page_of(username)?;
    let answer = net::fetch(Ask::get(page).timeout(Duration::from_secs(15)).cache(Cache::Ignore).most(2 << 20)).await.ok()?;
    if answer.status != 200 { return None }
    let html = String::from_utf8_lossy(&answer.body);
    let name = meta_content(&html, "og:title")
        .map(|title| title.trim_end_matches("’s profile").trim_end_matches("'s profile").trim().to_owned())
        .filter(|name| !name.is_empty())
        .unwrap_or_else(|| username.to_owned());
    let picture = meta_content(&html, "og:image")
        .and_then(|src| Url::parse(&src).ok())
        .filter(pplay_logic::letterboxd::LetterboxdVisit::is_picture);
    let bytes = match picture {
        Some(url) => net::fetch(Ask::get(url).timeout(Duration::from_secs(15)).cache(Cache::Ignore).most(8 << 20)).await.ok().filter(|res| res.status == 200).map(|res| res.body.to_vec()),
        None => None,
    };
    Some((LetterboxdProfile::new(username, &name), bytes))
}

fn meta_content(html: &str, property: &str) -> Option<String> {
    let needle = format!("property=\"{property}\"");
    let at = html.find(&needle)?;
    let tag_end = html[at..].find('>')? + at;
    let tag_start = html[..at].rfind('<')?;
    let tag = &html[tag_start..tag_end];
    let content_at = tag.find("content=\"")? + "content=\"".len();
    let rest = &tag[content_at..];
    let end = rest.find('"')?;
    Some(rest[..end].replace("&amp;", "&").replace("&#39;", "'").replace("&quot;", "\""))
}
