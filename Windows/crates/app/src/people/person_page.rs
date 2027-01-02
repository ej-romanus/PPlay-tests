//! Someone's picture, who they are, and everything they played in or made.

use crate::home::{blank_strip, home_section};
use crate::people::{WorkCard, face_portrait};
use crate::prelude::*;
use pplay_logic::people::{PersonPage as Someone, Works};

/// Someone's picture, who they are, and everything they played in or made.
pub struct PersonPage { pub person: Person, pub is_on_screen: bool }

impl View for PersonPage {
    fn body(&self, cx: &mut Cx) -> El {
        let (core, look, measures, is_still, is_on_screen) = (Core::shared(), Look::shared(), cx.measures(), cx.reduces_motion(), self.is_on_screen);
        let (person, page) = (&self.person, cx.keep(Someone::default));
        // Of their picture, for the top of the page.
        let found = cx.state(|| None::<Tone>);
        let tint = found.get().or_else(|| Pictures::shared().known_tint(person.picture.as_ref()));
        let (rows, has_answer, is_offline) = (page.rows.get(), page.has_answer.get(), core.is_offline.get());
        let about = Someone::about(person);
        // Where there is room, the picture and the words stand beside each other. Otherwise they come below the name.
        let has_lead = measures.kind() != MeasuresKind::Phone && !cx.text_size().is_accessibility();
        let lead = has_lead.then(|| NameLead { picture: person.picture.is_some().then(|| self.portrait(132.0)), width: 132.0, note: about.as_deref().map(Rc::from) });
        let head = (!has_lead && (person.picture.is_some() || about.is_some())).then(|| self.head(about, cx));
        let search = { let name = person.name.clone(); move || Places::shared().search(&name) };
        let search_words = || text(tr!("Search for %@", person.name));
        let is_there = rows.is_some();
        let content = match &rows {
            Some(rows) if !rows.rows.is_empty() => els![
                for_each(rows.rows.iter(), |row| row.name.clone(), |row| {
                    home_section(row.name.as_str(), strip(for_each(row.posters.iter(), |poster| poster.id.clone(), |poster| WorkCard { poster: poster.clone(), note: None }.el()))).el().pad_top(8.0)
                }),
                // The add-ons can have more, such as what they wrote.
                ThemeButton::new(ButtonLook::Quiet).height(48.0).button(search, search_words()).in_margins().pad_top(8.0),
            ],
            None if has_answer => els![home_section(tr!("Films"), blank_strip(measures.poster(), false)).el().pad_top(8.0)],
            _ => {
                let (is_again, again) = (!has_answer && !is_offline, page.clone());
                let buttons = els![
                    is_again.then(|| ThemeButton::new(ButtonLook::Main).height(50.0).fills().button(move || again.try_again(), text(tr!("Try again")))),
                    ThemeButton::new(if is_again { ButtonLook::Quiet } else { ButtonLook::Main }).height(50.0).fills().button(search, search_words()),
                ];
                els![notice(if has_answer { Icon::Film } else { Icon::Cloud }, Someone::problem(has_answer, is_offline), tr!("Your add-ons may still find films and series with %@.", person.name), buttons)
                    .pad_x(24.0).pad_top(30.0)]
            }
        };
        let (picture, who, attempt) = (person.picture.clone(), person.clone(), page.attempt.get());
        NamedPage { go_back: Some(Rc::new(|| Places::shared().go_back())), limit: Some(measures.grid()), glows: true, lead, ..NamedPage::new(person.name.as_str(), els![head, content]) }.el()
            .themed(tint).animation(Motion::page(is_still), (is_there, has_answer))
            .on_change_initial((is_on_screen, tint), move |_, (is_on_screen, tint)| if *is_on_screen { look.tint.set(*tint); look.is_past_glow.set(false) })
            .task(move || {
                let picture = picture.clone();
                async move {
                    let Some(picture) = picture else { return };
                    let tint = Pictures::shared().tint(&picture).await;
                    with_animation(Motion::page(is_still), || found.set(tint));
                }
            })
            .task_id((person.id.clone(), is_offline, attempt), move || { let (page, who) = (page.clone(), who.clone()); async move { page.look(Works::shared(), &who).await } })
    }
}

impl PersonPage {
    fn portrait(&self, size: f64) -> El { face_portrait(&self.person.name, self.person.picture.clone(), size).accessibility_hidden(true) }

    fn head(&self, about: Option<String>, cx: &mut Cx) -> El {
        let theme = cx.theme();
        hstack(16.0, els![
            self.person.picture.is_some().then(|| self.portrait(96.0)),
            about.map(|about| text(about).lettering(17.0, Regular).fg(theme.muted).fixed(false, true)),
        ]).in_margins()
    }
}
