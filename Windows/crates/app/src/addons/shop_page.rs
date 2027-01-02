//! Add-ons that can be added, from the lists that the viewer's own add-ons have. A tap looks at one first, as its link would.

use crate::prelude::*;
use crate::search::SearchField;
use crate::shell::follow;

/// Add-ons that can be added, from the lists that the viewer's own add-ons have. A tap looks at one first, as its link would.
pub struct ShopPage { pub go_back: Option<Act> }

impl View for ShopPage {
    fn body(&self, cx: &mut Cx) -> El {
        let (core, places) = (Core::shared(), Places::shared());
        let (words, gift, is_typing) = (cx.state(String::new), cx.state(|| None::<Gift>), cx.state(|| false));
        // None of the viewer's add-ons has such a list.
        let has_none = cx.state(|| false);
        let (shop, slot) = (core.shop.get(), cx.task_slot());
        let open: Rc<dyn Fn(Option<String>)> = Rc::new(move |list| slot.start(async move {
            match core.run(CoreCommand::OpenShop { list }).await { Ok(()) => has_none.set(false), Err(_) => has_none.set(core.shop.peek().is_none()) }
        }));
        // Nothing in this list gives what was asked for, and its chip isn't there to turn that off.
        let lacks_gift = gift.get().is_some_and(|gift| shop.as_ref().is_some_and(|shop| shop.state == LoadState::Ready && !shop.gifts().contains(&gift)));
        let content = match &shop {
            Some(shop) => els![
                (shop.state == LoadState::Ready).then(|| SearchField {
                    prompt: tr!("Name or what it does").into(), label: tr!("Search these add-ons").into(), ..SearchField::new(words.bind(), is_typing.bind(), move || is_typing.set(false))
                }.el().in_margins()),
                (shop.state == LoadState::Ready).then(|| word_button(tr!("I have a link"), 16.0, move || places.add_addon(None)).in_margins().pad_y(-10.0)),
                chips(shop, gift, &open, cx.measures().margin()),
                content(shop, &words.get(), gift.get(), is_typing, &open),
            ],
            None if has_none.get() => els![told(Icon::Puzzle, tr!("No list to look through"), tr!("None of your add-ons has a list of others. You can still add one with its link."),
                els![ThemeButton::new(ButtonLook::Main).height(50.0).fills().button(move || places.add_addon(None), text(tr!("Add an add-on")))])],
            None => els![loading(&cx.theme())],
        };
        NamedPage { go_back: self.go_back.clone(), ..NamedPage::new(tr!("Find add-ons"), content) }.el()
            .on_appear(move || if core.shop.peek().is_none() { open(None) })
            .on_change_initial(places.shop_gift.get(), move |_, wanted| if let Some(wanted) = *wanted { places.shop_gift.set(None); gift.set(Some(wanted)) })
            .on_change_initial(lacks_gift, move |_, lacks| if *lacks { gift.set(None) })
            .on_disappear(move || {
                // An add-on's own page or another place only hides this one.
                if !places.addons.peek().iter().chain(&places.settings.peek()).any(|step| *step == SettingsStep::Shop) { core.send(CoreCommand::CloseShop {}) }
            })
    }
}

fn chosen(shop: &Shop) -> Option<String> { shop.lists.iter().find(|list| list.selected).map(|list| list.id.clone()) }

fn chips(shop: &Shop, gift: State<Option<Gift>>, open: &Rc<dyn Fn(Option<String>)>, margin: f64) -> Option<El> {
    let (gifts, has_lists) = (shop.gifts(), shop.lists.len() > 1);
    if !has_lists && gifts.len() < 2 { return None }
    let mut all: Vec<El> = vec![];
    if has_lists {
        all.extend(shop.lists.iter().map(|list| {
            let (open, id, is_on) = (open.clone(), list.id.clone(), list.selected);
            chip(Shop::name(list), is_on, move || { gift.set(None); if !is_on { open(Some(id.clone())) } }).id(list.id.clone())
        }));
        if gifts.len() > 1 { all.push(spacer(0.0).width(8.0)) }
    }
    if gifts.len() > 1 { all.extend(gifts.into_iter().map(|one| chip(one.name(), gift.get() == Some(one), move || gift.set(if gift.peek() == Some(one) { None } else { Some(one) })).id(one as usize))) }
    Some(with_arrows(scroll(Axis::Across, hstack(6.0, all)).margins(Insets::new(0.0, margin, 0.0, margin)).no_bar(), 32.0))
}

fn content(shop: &Shop, words: &str, gift: Option<Gift>, is_typing: State<bool>, open: &Rc<dyn Fn(Option<String>)>) -> El {
    let (core, places) = (Core::shared(), Places::shared());
    match shop.state {
        LoadState::Waiting | LoadState::Loading => part(|cx| loading(&cx.theme())),
        LoadState::Failed => {
            let is_offline = core.is_offline.get();
            let (again, later, list, same) = (open.clone(), open.clone(), chosen(shop), chosen(shop));
            told(if is_offline { Icon::Cloud } else { Icon::Refresh }, if is_offline { tr!("You’re offline") } else { tr!("This list didn’t load") },
                if is_offline { tr!("It comes in as soon as you’re online again.") } else { tr!("It may be busy, or your connection may be weak.") }, els![
                    ThemeButton::new(ButtonLook::Main).height(50.0).fills().button(move || again(list.clone()), text(tr!("Try again"))),
                    ThemeButton::new(ButtonLook::Quiet).height(50.0).fills().button(move || places.add_addon(None), text(tr!("I have a link"))),
                ]).on_change(is_offline, move |_, is| if !is { later(same.clone()) })
        }
        LoadState::Empty => nothing(),
        LoadState::Ready => {
            let items: Vec<ShopItem> = shop.items(words, gift).into_iter().cloned().collect();
            if items.is_empty() { return nothing() }
            vstack(20.0, els![
                card(els![lazy_vstack(0.0, items.into_iter().enumerate().map(|(at, item)| {
                    let id = item.addon.url.clone();
                    vstack(0.0, els![(at > 0).then(rule), line(item, is_typing)]).id(id)
                }).collect::<Vec<_>>()).align(H::Leading)]),
                remark(tr!("Other people make these add-ons, and nobody at PPlay has checked them. Add only what you trust.")),
            ]).align(H::Leading)
        }
    }
}

fn line(item: ShopItem, is_typing: State<bool>) -> El {
    let (address, is_added) = (item.addon.url.clone(), item.installed);
    let line = shop_line(item);
    if is_added { return line.press_button(move || follow(SettingsStep::Addon(address.clone()))) }
    line.press_button(move || { is_typing.set(false); Places::shared().add_addon(Some(address.clone())) }).accessibility_hint(tr!("Looks at it before you add it"))
}

fn loading(theme: &Theme) -> El { spinner(32.0, theme.text).fill_width(H::Center).pad_top(60.0).accessibility_label(tr!("Loading the list")) }

fn nothing() -> El { told(Icon::Puzzle, tr!("Nothing here"), tr!("No add-on in this list fits. Try another word or another list."), vec![]) }

fn told(icon: Icon, title: String, words: String, buttons: Vec<El>) -> El { notice(icon, title, words, buttons).pad_x(24.0).pad_top(60.0) }

fn shop_line(item: ShopItem) -> El {
    part(move |cx| {
        let (theme, is_large, addon) = (cx.theme(), cx.text_size().is_accessibility(), &item.addon);
        let gives = addon.gives_text();
        let added = || text(tr!("Added")).lettering(14.0, Regular).fg(theme.muted);
        hstack(13.0, els![
            addon_tile(&addon.name, addon.shown_logo().cloned(), 44.0),
            vstack(2.0, els![
                text(addon.name.clone()).lettering(16.0, SemiBold).fg(theme.text),
                (!gives.is_empty()).then(|| text(gives).lettering(14.0, Medium).fg(theme.text)),
                addon.description.clone().filter(|about| !about.is_empty()).map(|about| text(about).lettering(14.0, Regular).fg(theme.muted).line_limit(if is_large { 4 } else { 2 })),
                (item.installed && is_large).then(added),
            ]).align(H::Leading).text_align(H::Leading).fill_width(H::Leading),
            (item.installed && !is_large).then(added),
            if item.installed { icon(Icon::Right, 16.0).fg(theme.muted) } else { icon(Icon::Plus, 20.0).fg(theme.ink) },
        ]).pad_x(14.0).pad_y(10.0).min_height(72.0).content_shape(Shape::RECT).says(Says { is_whole: true, ..Says::default() })
    })
}
