//! The films and episodes on this device, the room they take, and those on their way.

use pplay_logic::downloads::{
    Download, DownloadGetter, DownloadGroup, DownloadList, DownloadRoom, DownloadWords, Downloads, DownloadsPage as PageLogic, GroupWords, HowWords, LoadingEnd,
    RemoveWatched as RemoveLogic, WayButton,
};

use crate::downloads::DownloadFace;
use crate::home::home_section;
use crate::prelude::*;
use crate::title::AsksAboutDownloads;

/// The films and episodes on this device, the room they take, and those on their way.
pub struct DownloadsPage { pub go_back: Option<Act> }

impl View for DownloadsPage {
    fn body(&self, cx: &mut Cx) -> El {
        let (measures, is_large) = (cx.measures(), cx.text_size().is_accessibility());
        let (asked, asks_all) = (cx.state(|| None::<Download>), cx.state(|| false));
        let has_columns = measures.kind() == MeasuresKind::Wide && !is_large;
        let lists = vstack(26.0, els![
            OnItsWay { ask: asked }.el(),
            ReadyList { ask: asked }.el(),
            RemoveWatched {}.el(),
            NoDownloads {}.el(),
        ]).align(H::Leading);
        let how = HowView { remove_all: Rc::new(move || asks_all.set(true)) }.el();
        let body = if has_columns {
            let cut = 10.0 - measures.margin();
            hstack(0.0, els![lists.pad_trailing(cut.max(0.0)), how.pad_leading(cut.max(0.0))]).align(V::Top)
        } else {
            vstack(26.0, els![lists, how]).align(H::Leading)
        };
        let failed = Downloads::shared().items().iter().filter(|one| one.state.is_failed() && one.again.is_none()).map(|one| one.id).collect::<Vec<_>>();
        NamedPage { go_back: self.go_back.clone(), limit: Some(if has_columns { 1400.0 } else { 960.0 }), ..NamedPage::new(tr!("Downloads"), els![
            RoomView {}.el(),
            body,
        ]) }.el()
            .asks_about(asked.bind())
            .on_change_initial(failed, |_, _| Downloads::shared().see_failed())
            .dialog(asks_all.bind(), || Dialog::new(tr!("Remove all downloads?")).message(tr!("This also stops what is on its way."))
                .button(tr!("Remove all"), ButtonRole::Destructive, || Downloads::shared().remove_all())
                .button(tr!("Cancel"), ButtonRole::Cancel, || {}))
    }
}

/// How full the device is.
struct RoomView {}

impl View for RoomView {
    fn body(&self, cx: &mut Cx) -> El {
        let (theme, total) = (cx.theme(), cx.state(|| None::<i64>));
        let downloads = Downloads::shared();
        let (used, free) = (downloads.used(), downloads.free.get());
        let room = DownloadRoom::new(used, free, total.get());
        let theme_bar = theme.clone();
        let bar = geometry(move |area, _| {
            let width = area.size.w;
            hstack(0.0, els![
                color(theme_bar.muted.opacity(0.55)).width(width * room.others),
                color(theme_bar.ink).width(if used > 0 { (width * room.own).max(3.0) } else { 0.0 }),
            ]).height(8.0)
        }).height(8.0).back(theme.surface, Shape::rounded(theme.bar_corner.min(4.0))).accessibility_hidden(true);
        let room_text = PageLogic::room(used, free);
        vstack(9.0, els![bar, text(room_text).lettering(15.0, Regular).fg(theme.muted)]).align(H::Leading).in_margins()
            .task(move || async move {
                let downloads = Downloads::shared();
                downloads.measure().await;
                total.set(downloads.capacity().await);
            })
    }
}

// MARK: On its way

struct OnItsWay { ask: State<Option<Download>> }

impl View for OnItsWay {
    fn body(&self, cx: &mut Cx) -> El {
        let (downloads, getter, is_still) = (Downloads::shared(), DownloadGetter::shared(), cx.reduces_motion());
        let items = downloads.items();
        let moving: Vec<Download> = items.on_their_way().into_iter().cloned().collect();
        let series = getter.series();
        if moving.is_empty() && series.is_empty() { return empty() }
        let refs: Vec<&Download> = moving.iter().collect();
        let ways = WayButton::all(&refs, downloads.hold.get());
        let mut lines = Vec::new();
        for item in &moving {
            let ask = self.ask;
            let picked = item.clone();
            lines.push(loading_line(item, Rc::new(move || ask.set(Some(picked.clone())))).id(item.id));
        }
        for title in &series { lines.push(finding_line(title).id(("find", title.id.clone()))) }
        let ids: Vec<_> = moving.iter().map(|one| one.id).collect();
        let list = card(ruled(lines)).animation(Motion::quick(is_still), ids);
        let buttons = (!ways.is_empty()).then(|| {
            custom(Wrap { gap: 22.0, line_gap: 0.0 }, ways.into_iter().map(|way| word_button(way.name(), 16.0, move || way.press(Downloads::shared()))).collect()).in_margins()
        });
        home_section(tr!("On its way"), vstack(12.0, els![list, buttons]).align(H::Leading)).el()
    }
}

fn finding_line(title: &TitleRef) -> El {
    let (title, left, id) = (title.clone(), DownloadGetter::shared().left(&title.id), title.id.clone());
    part(move |cx| {
        let (theme, is_offline, id) = (cx.theme(), cx.is_offline(), id.clone());
        let face = DownloadFace { title: Some(title.clone()), name: title.name.clone(), notes: vec![DownloadWords::finding(left, is_offline)], number: Some(left as i64), ..DownloadFace::default() }.el();
        let stop = icon_button(tr!("Stop looking for episodes of %@", title.name), Icon::Close, 20.0, move || DownloadGetter::shared().stop(&id)).fg(theme.muted);
        download_row(face, stop)
    })
}

fn loading_line(item: &Download, ask: Act) -> El {
    let (item, end, is_held) = (item.clone(), LoadingEnd::of(&item.state), Downloads::shared().hold.get().is_some());
    let (name, notes, number, share) = (item.line(), PageLogic::notes(&item), PageLogic::number(&item, is_held), PageLogic::part(&item));
    let (button_label, button_icon, end_item) = (format!("{}, {}", end.name(), item.spoken_name()), icon_of(end.icon()), item.clone());
    part(move |cx| {
        let theme = cx.theme();
        let ask = ask.clone();
        let face = DownloadFace { title: Some(item.pictured()), name: name.clone(), notes: notes.clone(), number, part: share, ..DownloadFace::default() }.el()
            .press_button(move || ask()).accessibility_hint(tr!("Asks what to do with it"));
        let end_item = end_item.clone();
        let action = icon_button(button_label.clone(), button_icon, 23.0, move || end.press(&end_item, Downloads::shared())).fg(theme.ink);
        download_row(face, action)
    })
}

// MARK: Ready list

struct ReadyList { ask: State<Option<Download>> }

impl View for ReadyList {
    fn body(&self, _: &mut Cx) -> El {
        let items = Downloads::shared().items();
        let groups = DownloadGroup::all(items.iter().filter(|one| one.is_playable()));
        if groups.is_empty() { return empty() }
        let ask = self.ask;
        let rows = groups.into_iter().map(|group| { let id = group.id.clone(); ReadyGroup { group, ask }.el().id(id) });
        home_section(tr!("Ready without a connection"), card(ruled(rows))).el()
    }
}

struct RemoveWatched {}

impl View for RemoveWatched {
    fn body(&self, cx: &mut Cx) -> El {
        let (core, asks) = (Core::shared(), cx.state(|| false));
        let items = Downloads::shared().items();
        let Some(watched) = core.watched.with(|films| RemoveLogic::of(&items, films)) else { return empty() };
        let (label, question, message, ids) = (watched.name(), watched.question(), watched.message(), watched.watched.iter().map(|one| one.id).collect::<Vec<_>>());
        danger_button(label, 16.0, move || asks.set(true)).in_margins()
            .dialog(asks.bind(), move || {
                let ids = ids.clone();
                Dialog::new(question.clone()).message(message.clone())
                    .button(tr!("Remove"), ButtonRole::Destructive, move || for id in &ids { Downloads::shared().remove(*id) })
                    .button(tr!("Cancel"), ButtonRole::Cancel, || {})
            })
    }
}

struct ReadyGroup { group: DownloadGroup, ask: State<Option<Download>> }

impl View for ReadyGroup {
    fn body(&self, cx: &mut Cx) -> El {
        let (core, is_open, asks_all, is_offline, is_still) = (Core::shared(), cx.state(|| false), cx.state(|| false), cx.is_offline(), cx.reduces_motion());
        let Some(first) = self.group.items.first().cloned() else { return empty() };
        let (watched, going) = (core.watched.get(), core.continue_watching.get());
        let words = GroupWords { group: &self.group, films: &watched, going: &going };
        let next = words.next().cloned().unwrap_or_else(|| first.clone());
        let (group_notes, remove_name, (remove_q, remove_m)) = (words.notes(), words.remove_name(), words.remove_all());
        let (group_ids, series_ref) = (self.group.items.iter().map(|one| one.id).collect::<Vec<_>>(), TitleRef::new(&first.title.r#type, &first.title.id, &first.title.name));
        let is_many = self.group.items.len() > 1;
        let play_next = play_button(first.title.name.clone(), next.clone());

        let face = if is_many {
            let (open_now, ask_menu, open_ref, play_item, menu_ids) = (is_open.get(), asks_all, series_ref.clone(), next.clone(), group_ids.clone());
            let _ = menu_ids;
            DownloadFace { title: Some(first.pictured()), name: first.title.name.clone(), notes: group_notes, is_open: Some(open_now), ..DownloadFace::default() }.el()
                .press_button(move || with_animation(Motion::quick(is_still), || is_open.set(!open_now)))
                .context_menu(move || {
                    let (play_item, open_ref) = (play_item.clone(), open_ref.clone());
                    let mut items = vec![MenuItem::new(tr!("Play"), move || play_download(&play_item)).icon(icon(Icon::Play, 18.0))];
                    if !is_offline { items.push(MenuItem::new(tr!("Go to its page"), move || Places::shared().open_title(open_ref.clone())).icon(icon(Icon::Info, 18.0))) }
                    items.push(MenuItem::new(remove_name.clone(), move || ask_menu.set(true)).destructive());
                    items
                })
                .says(Says { value: Some(if open_now { tr!("Open") } else { tr!("Closed") }.into()), hint: Some(tr!("Shows its episodes").into()), ..Says::default() })
        } else {
            let seen = words.seen(&first);
            let ask = self.ask;
            let item_menu = first.clone();
            menu(move || single_choices(&item_menu, is_offline, ask), move |_, _| {
                DownloadFace { title: Some(first.pictured()), name: first.title.name.clone(), notes: group_notes.clone(), seen, ..DownloadFace::default() }.el()
            })
        };

        let mut rows = vec![download_row(face, play_next)];
        if is_open.get() && is_many {
            for item in &self.group.items {
                let (seen, note, ask) = (words.seen(item), words.episode_note(item), self.ask);
                let (item_menu, ep_line, play_item) = (item.clone(), item.line(), item.clone());
                rows.push(rule().pad_leading(12.0));
                let ep_face = menu(move || single_choices(&item_menu, is_offline, ask), move |_, _| {
                    DownloadFace { name: ep_line.clone(), notes: vec![note.clone()], seen, ..DownloadFace::default() }.el().pad_leading(8.0)
                });
                rows.push(download_row(ep_face, play_button(item.spoken_name(), play_item)));
            }
            rows.push(rule().pad_leading(12.0));
            let open_ref = series_ref.clone();
            rows.push(custom(Wrap { gap: 22.0, line_gap: 0.0 }, els![
                (!is_offline).then(|| word_button(tr!("Go to its page"), 16.0, move || Places::shared().open_title(open_ref.clone()))),
                danger_button(words.remove_name(), 16.0, move || asks_all.set(true)),
            ]).pad_x(20.0));
        }

        vstack(0.0, rows).align(H::Leading).dialog(asks_all.bind(), move || {
            let ids = group_ids.clone();
            Dialog::new(remove_q.clone()).message(remove_m.clone())
                .button(tr!("Remove them"), ButtonRole::Destructive, move || for id in &ids { Downloads::shared().remove(*id) })
                .button(tr!("Cancel"), ButtonRole::Cancel, || {})
        })
    }
}

fn single_choices(item: &Download, is_offline: bool, ask: State<Option<Download>>) -> Vec<MenuItem> {
    let (play_item, open_ref, remove_item) = (item.clone(), item.title.clone(), item.clone());
    let mut choices = vec![MenuItem::new(tr!("Play"), move || play_download(&play_item)).icon(icon(Icon::Play, 18.0))];
    if !is_offline { choices.push(MenuItem::new(tr!("Go to its page"), move || Places::shared().open_title(open_ref.clone())).icon(icon(Icon::Info, 18.0))) }
    if let Some(path) = Downloads::shared().item(item).and_then(|one| one.url.to_file_path().ok()) {
        choices.push(MenuItem::new(tr!("Show in Explorer"), move || pplay_window::show_file(&path)).icon(icon(Icon::Doc, 18.0)));
    }
    choices.push(MenuItem::new(tr!("Remove download"), move || ask.set(Some(remove_item.clone()))).destructive());
    choices
}

fn play_download(item: &Download) { Stage::shared().play(&item.title, PlayWishes { about: Some(item.about.clone()), from_start: false }, Core::shared()) }

fn play_button(name: String, item: Download) -> El {
    part(move |cx| {
        let item = item.clone();
        icon_button(tr!("Play %@", name), Icon::Play, 22.0, move || play_download(&item)).fg(cx.theme().ink)
    })
}

fn download_row(face: El, end: El) -> El {
    hstack(6.0, els![face.fill_width(H::Leading), end.min_size(48.0, 48.0)]).pad_leading(12.0).pad_trailing(6.0).pad_y(11.0)
}

struct NoDownloads {}

impl View for NoDownloads {
    fn body(&self, _: &mut Cx) -> El {
        if !PageLogic::is_empty() { return empty() }
        notice_with(Icon::Drop, Some(EmptyScene::new(Icon::Drop, vec![])), tr!("Nothing downloaded yet"),
                    tr!("Open a film or series and choose Download. It then plays without a connection."),
                    els![ThemeButton::new(ButtonLook::Main).height(50.0).fills().button(|| Places::shared().show(Place::Home), text(tr!("Find something")))])
            .in_margins().pad_y(30.0)
    }
}

// MARK: How downloads work

struct HowView { remove_all: Act }

impl View for HowView {
    fn body(&self, _: &mut Cx) -> El {
        let downloads = Downloads::shared();
        let only_wifi = Bind::new(move || downloads.only_wifi(), move |on| downloads.set_only_wifi(on));
        let keeps_ahead = Bind::new(move || downloads.keeps_ahead(), move |on| downloads.set_keeps_ahead(on));
        let takes_smaller = Bind::new(move || downloads.takes_smaller(), move |on| downloads.set_takes_smaller(on));
        let spare = Bind::new(move || downloads.spare(), move |value| downloads.set_spare(value));
        let spares = HowWords::spares(downloads.spare());
        let has_items = !downloads.items().is_empty();
        let remove = self.remove_all.clone();
        vstack(13.0, els![
            home_section(tr!("How downloads work"), card(ruled([
                switch_line(only_wifi, line_words(tr!("Only on Wi-Fi"), tr!("A phone’s hotspot counts as mobile data."))),
                switch_line(keeps_ahead, line_words(tr!("Keep the next episodes ready"), tr!("While you watch a downloaded episode, the next two come by themselves. Watched ones go."))),
                switch_line(takes_smaller, line_words(tr!("Take smaller files"), tr!("Films up to 12 GB and episodes up to 4 GB, where there are such copies."))),
                choice_line(tr!("Always leave free"), None, spares, spare, |bytes| DownloadWords::size(*bytes)),
            ]))).el(),
            remark(HowWords::remark()),
            has_items.then(|| danger_button(tr!("Remove all downloads"), 16.0, move || remove()).in_margins()),
        ]).align(H::Leading)
    }
}
