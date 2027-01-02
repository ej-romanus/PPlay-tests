//! Looks at a link first, shows whose it is, and only then offers to add it.

use std::cell::{Cell, RefCell};

use pplay_logic::addons::AddonCheck;
use pplay_logic::core::Words as Sentences;
use pplay_logic::settings::AddonLinks;

use crate::prelude::*;

/// Looks at a link first, shows whose it is, and only then offers to add it.
pub struct AddAddonSheet {}

/// What the sheet knows. All of it goes with the sheet.
struct Adding {
    link: Signal<String>,
    /// The link that was looked at last.
    asked: RefCell<Option<String>>,
    is_nonsense: Signal<bool>,
    adds: Signal<bool>,
    /// Why the add-on wasn't added.
    problem: Signal<Option<String>>,
    /// Of a message with several, the ones after this.
    others: Signal<Vec<String>>,
    count: Signal<usize>,
    /// Something played before this sheet.
    played_before: Cell<bool>,
    /// The address of the add-on that goes once the new one is there.
    replaced: RefCell<Option<String>>,
    looking: TaskSlot,
}

impl Adding {
    fn new() -> Adding {
        Adding {
            link: Signal::default(), asked: RefCell::default(), is_nonsense: Signal::default(), adds: Signal::default(), problem: Signal::default(), others: Signal::default(), count: Signal::default(),
            played_before: Cell::new(Core::shared().gives_sources()), replaced: RefCell::default(), looking: TaskSlot::default(),
        }
    }

    fn check(&self) -> AddonCheck {
        let core = Core::shared();
        AddonCheck::new(core.addon_found.get().as_ref(), self.is_nonsense.get(), self.adds.get(), &core.addons.get(), Places::shared().setting_up.get().as_deref())
    }

    /// The first add-on with something to play is in.
    fn is_ready(&self, check: &AddonCheck) -> bool { matches!(check, AddonCheck::Added(_)) && !self.played_before.get() && Core::shared().gives_sources() && self.others.get().is_empty() }

    fn add(&self, old: Option<&Addon>) {
        self.problem.set(None);
        self.adds.set(true);
        self.replaced.replace(old.map(|old| old.url.clone()));
        Core::shared().send(CoreCommand::InstallAddon {});
    }

    /// One address, or a message with some in it.
    fn take(self: &Rc<Self>, words: &str) {
        let others = AddonLinks::all(words);
        self.count.set(others.len());
        let is_one = others.is_empty();
        self.others.set(others);
        if is_one { self.link.set(words.trim().to_owned()); self.look() } else { self.next() }
    }

    fn next(self: &Rc<Self>) {
        let mut others = self.others.peek();
        if others.is_empty() { return }
        self.link.set(others.remove(0));
        self.others.set(others);
        self.look()
    }

    fn look(self: &Rc<Self>) {
        let words = self.link.peek();
        if words.is_empty() { return }
        self.start_again();
        self.asked.replace(Some(words.clone()));
        let me = Rc::downgrade(self);
        self.looking.start(async move {
            let found = Core::shared().run(CoreCommand::FindAddon { url: words.clone() }).await;
            if let Some(me) = me.upgrade().filter(|_| found.is_err()) { let is_same = me.asked.borrow().as_ref() == Some(&words); me.is_nonsense.set(is_same) }
        });
    }

    fn start_again(&self) {
        self.asked.replace(None);
        self.is_nonsense.set(false);
        self.adds.set(false);
        self.replaced.replace(None);
        self.problem.set(None);
        Core::shared().send(CoreCommand::ForgetAddon {});
    }
}

impl View for AddAddonSheet {
    fn body(&self, cx: &mut Cx) -> El {
        let (core, places) = (Core::shared(), Places::shared());
        let (adding, theme, height) = (cx.keep(Adding::new), cx.theme(), cx.state(|| 300.0));
        let letters = cx.letters();
        let (check, account) = (adding.check(), core.account.get());
        let is_ready = adding.is_ready(&check);
        let (one, two, three, four, five) = (adding.clone(), adding.clone(), adding.clone(), adding.clone(), adding.clone());
        let inside = vstack(16.0, els![
            self.head(&adding, &theme),
            field(&adding, &check, cx),
            answer(&check, is_ready, &theme),
            adding.problem.get().map(|problem| message(Icon::Info, tr!("It wasn’t added"), problem)),
            (check.can_add() && account.addons_failed).then(|| message(Icon::Info, tr!("Your account’s add-ons didn’t load"), tr_known("The add-ons in your account haven't loaded yet. Try again once you are connected."))),
            button(&adding, &check, is_ready, account.addons_failed),
            (!adding.others.get().is_empty() && !check.is_done()).then(|| ThemeButton::new(ButtonLook::Quiet).fills().button(move || one.next(), text(tr!("Leave this one out"))).disabled(adding.adds.get())),
        ]).align(H::Leading).pad_x(20.0).pad_top(24.0).pad_bottom(16.0).on_geometry_change(|geo| geo.size.h, move |now| height.set(*now));
        scroll(Axis::Down, inside).no_bar().el().fg(theme.text).width((520.0 * letters).round()).height(height.get().min(560.0 * letters)).background(color(theme.sheet))
            .on_appear(move || core.send(CoreCommand::ForgetAddon {}))
            // One can also come from the add-on's own page while this is open.
            .on_change_initial(places.addon_link.get(), move |_, chosen| if let Some(chosen) = chosen { places.addon_link.set(None); two.take(chosen) })
            .on_disappear(move || core.send(CoreCommand::ForgetAddon {}))
            .on_change(adding.link.get(), move |_, link| { let is_other = three.asked.borrow().as_ref().is_some_and(|asked| asked != link); if is_other { three.start_again() } })
            .on_change(core.notice(NoticeKind::AddonNotChanged), move |_, notice| {
                let Some(notice) = notice else { return };
                four.problem.set(Some(notice.why()));
                four.adds.set(false);
                four.replaced.replace(None);
                core.drop_notice(NoticeKind::AddonNotChanged);
            })
            .on_change(core.addon_found.get().map(|found| found.installed), move |_, _| {
                let Some(new) = core.addon_found.peek().filter(|found| found.installed) else { return };
                let Some(old) = five.replaced.take() else { return };
                if let Some(url) = address(&old) { core.send(CoreCommand::RemoveAddon { url }) }
                places.addon_moved(&old, &new.url);
            })
    }
}

impl AddAddonSheet {
    fn head(&self, adding: &Adding, theme: &Theme) -> El {
        let (count, left) = (adding.count.get(), adding.others.get().len());
        hstack(8.0, els![
            text(if count > 1 { tr!("Add-on %@ of %@", count - left, count) } else { tr!("Add an add-on") }).lettering(23.0, Bold).tracking(-0.23).says(Says { role: Some(Role::Heading), ..Says::default() }),
            spacer(8.0),
            icon_button_on(tr!("Close"), Icon::Close, 22.0, Some(theme.surface), dismiss),
        ])
    }
}

fn dismiss() { Places::shared().adds_addon.set(false) }

fn field(adding: &Rc<Adding>, check: &AddonCheck, cx: &mut Cx) -> El {
    let (theme, is_large, wants_link) = (cx.theme(), cx.text_size().is_accessibility(), check.wants_link());
    // It takes the place of whatever is in the field, such as the link of an add-on that had to be set up first.
    let paste = || {
        let adding = adding.clone();
        ThemeButton::new(ButtonLook::Tinted).height(36.0).padding(14.0).button(move || if let Some(words) = pplay_window::pasted() { adding.take(&words) }, text(tr!("Paste")))
    };
    let submit = adding.clone();
    vstack(8.0, els![
        text(tr!("Its link")).lettering(14.0, SemiBold).accessibility_hidden(true),
        hstack(8.0, els![
            text_field(adding.link.state().bind(), tr!("Paste it here")).prompt_color(theme.muted.into()).tint(theme.accent.into()).on_submit(move || submit.take(&submit.link.peek())).el()
                .accessibility_label(tr!("Its link")).fill_width(H::Leading),
            (wants_link && !is_large).then(|| paste().pad_trailing(-10.0)),
        ]).boxed().disabled(adding.adds.get()),
        // Beside it, very large text would leave no room for the link.
        (wants_link && is_large).then(paste),
    ]).align(H::Leading)
}

fn main_button(words: String, act: impl Fn() + 'static) -> El { ThemeButton::new(ButtonLook::Main).fills().button(act, text(words)) }

fn button(adding: &Rc<Adding>, check: &AddonCheck, is_ready: bool, has_failed: bool) -> El {
    let (one, two) = (adding.clone(), adding.clone());
    let (link, adds, places) = (adding.link.get(), adding.adds.get(), Places::shared());
    let done = |words| main_button(words, dismiss);
    vstack(16.0, match check {
        AddonCheck::Typing => els![
            main_button(tr!("Check the link"), move || one.take(&one.link.peek())).disabled(link.is_empty()),
            link.is_empty().then(|| word_button(tr!("No link? Find one in the list"), 16.0, move || { dismiss(); places.find_addons() }).fill_width(H::Center)),
        ],
        AddonCheck::Looking => els![main_button(tr!("Checking"), || {}).disabled(true)],
        AddonCheck::Nonsense | AddonCheck::Silent | AddonCheck::NotAddon => els![main_button(tr!("Check again"), move || one.look()).disabled(link.is_empty())],
        AddonCheck::Found(_) | AddonCheck::Replaces(..) if has_failed => els![main_button(tr!("Try again"), || Core::shared().refresh())],
        AddonCheck::Found(addon) => els![main_button(tr!("Add %@", addon.name), move || one.add(None)).disabled(adds)],
        AddonCheck::Replaces(_, old) => {
            let old = old.clone();
            els![main_button(tr!("Replace it"), move || one.add(Some(&old))).disabled(adds), ThemeButton::new(ButtonLook::Quiet).fills().button(move || two.add(None), text(tr!("Keep both"))).disabled(adds)]
        }
        AddonCheck::NeedsSetup(addon) => els![addon.settings().map(|page| main_button(tr!("Open its page"), move || open_url(&page)))],
        AddonCheck::Added(_) if is_ready => els![
            main_button(places.waiting_title().map_or_else(|| tr!("Find something to watch"), |title| tr!("Back to %@", title.name)), move || { dismiss(); places.leave_addons() }),
            ThemeButton::new(ButtonLook::Quiet).fills().button(dismiss, text(tr!("Done"))),
        ],
        AddonCheck::Here(_) | AddonCheck::Added(_) => els![if adding.others.get().is_empty() { done(tr!("Done")) } else { main_button(tr!("Next"), move || one.next()) }],
    }).fill_width(H::Center)
}

/// What came of looking at the link.
/// - `is_ready`: it is the first one with something to play.
fn answer(check: &AddonCheck, is_ready: bool, theme: &Theme) -> Option<El> {
    Some(match check {
        AddonCheck::Typing => return None,
        AddonCheck::Looking => hstack(13.0, els![spinner(16.0, theme.text), text(tr!("Looking for the add-on")).lettering(16.0, Regular)]).padding(14.0).fill_width(H::Leading)
            .back(theme.surface, Shape::rounded(theme.still_corner)),
        AddonCheck::Nonsense => message(Icon::Info, tr!("That isn’t a link"), tr!("Copy the add-on’s whole link. It usually ends in manifest.json.")),
        AddonCheck::Silent => message(Icon::Info, tr!("Nothing answers there"), tr!("Check the link and your connection. The add-on may also be down for now.")),
        AddonCheck::NotAddon => message(Icon::Info, tr!("That link isn’t an add-on"), tr!("Something answered, but there is no add-on on that page. Links to add-ons usually end in manifest.json.")),
        AddonCheck::Found(addon) => found(addon, None, theme),
        AddonCheck::Replaces(addon, _) => found(addon, Some(tr!("You have this one already, with other settings.")), theme),
        AddonCheck::NeedsSetup(addon) => vstack(16.0, els![
            found(addon, None, theme),
            message(Icon::Gear, tr!("Set it up first"), tr!("This add-on has a page of its own for that. Choose Install there and come back, or copy its link and paste it here.")),
        ]),
        AddonCheck::Here(addon) => found(addon, Some(tr!("It’s one of your add-ons already")), theme),
        AddonCheck::Added(_) if is_ready => message(Icon::Check, tr!("You’re ready"), tr!("Choose a film and press Play.")),
        AddonCheck::Added(addon) => message(Icon::Check, tr!("%@ is ready", addon.name), tr!("It is asked from now on.")),
    })
}

fn found(addon: &Addon, note: Option<String>, theme: &Theme) -> El {
    let gives = Sentences::list(&addon.gives.iter().map(|gift| gift.name().in_sentence()).collect::<Vec<_>>());
    let words = note.or_else(|| if gives.is_empty() { addon.description.clone() } else { Some(tr!("Gives you %@", gives)) });
    hstack(14.0, els![
        addon_tile(&addon.name, addon.shown_logo().cloned(), 52.0),
        vstack(3.0, els![text(addon.name.clone()).lettering(17.0, Bold), words.map(|words| text(words).lettering(14.0, Regular).fg(theme.muted).line_limit(4))]).align(H::Leading),
        spacer(0.0),
    ]).padding(14.0).back(theme.surface, Shape::rounded(theme.still_corner)).says(Says { is_whole: true, ..Says::default() })
}
