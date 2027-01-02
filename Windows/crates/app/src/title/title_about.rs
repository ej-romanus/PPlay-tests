//! The end of a title's page.

use crate::people::CastStrip;
use crate::prelude::*;
use pplay_logic::people::{CastStrip as Faced, Faces};
use pplay_logic::title::{CalloutFacts, TitleAbout as About, TitleFact, TitlePage as Known};
use rustc_hash::FxHashMap;

/// The end of a title's page: who made it, who plays in it, and what else is known. A name leads to what else they did.
pub struct TitleAbout { pub page: Rc<Known> }

type People = Rc<FxHashMap<String, Person>>;

impl View for TitleAbout {
    fn body(&self, cx: &mut Cx) -> El {
        // By their names.
        let (measures, is_still, is_large, known) = (cx.measures(), cx.reduces_motion(), cx.text_size().is_accessibility(), cx.state(People::default));
        let Some(details) = self.page.details() else { return empty() };
        let (cast, directors): (Rc<[String]>, Rc<[String]>) = (About::names(&details.cast).into(), About::names(&details.directors).into());
        let about = CalloutFacts::shared().shown(&self.page.title.id);
        let facts = About::facts(details, about.as_ref().and_then(|about| about.awards.as_deref()), Date::now());
        if cast.is_empty() && directors.is_empty() && facts.is_empty() { return empty() }
        let people = known.get();
        let has_faces = Faced::is_worth_it(&cast, &people);
        let (names, guides) = ((!cast.is_empty() && !has_faces).then(|| named(tr!("Cast"), &cast, &people)), (!directors.is_empty()).then(|| named(About::directors(directors.len()), &directors, &people)));
        let rest = if measures.kind() == MeasuresKind::Wide && measures.has_top_bar() && !is_large {
            let columns = About::columns(&facts).into_iter().map(|column| {
                vstack(18.0, column.iter().map(|fact| fact_line(fact).id(&fact.name)).collect()).align(H::Leading).max_width_at(260.0, H::Leading).id(&column[0].name)
            }).collect::<Vec<_>>();
            vstack(18.0, els![names, hstack(48.0, els![guides.map(|guides| guides.max_width_at(260.0, H::Leading)), columns]).align(V::Top)]).align(H::Leading)
        } else {
            vstack(18.0, els![names, guides, facts.iter().map(|fact| fact_line(fact).id(&fact.name)).collect::<Vec<_>>()]).align(H::Leading).max_width_at(760.0, H::Leading)
        };
        let (everyone, id): (Rc<[String]>, _) = (cast.iter().chain(directors.iter()).cloned().collect(), self.page.title.id.clone());
        vstack(if measures.kind() == MeasuresKind::Phone { 16.0 } else { 18.0 }, els![
            has_faces.then(|| row_head(tr!("Cast"))),
            has_faces.then(|| { let all = people.clone(); CastStrip { people: cast.clone(), known: people.clone(), look: Rc::new(move |name| look_for(name, &all)) }.el().pad_bottom(14.0) }),
            row_head(About::title(details)),
            rest.pad_x(measures.margin()),
        ]).align(H::Leading).task_id(id.clone(), move || {
            let (everyone, id) = (everyone.clone(), id.clone());
            async move {
                let found = Faces::shared().people(&everyone, &id).await;
                if !found.is_empty() { with_animation(Motion::page(is_still), || known.set(Rc::new(found))) }
            }
        })
    }
    fn same(&self, other: &Self) -> bool { Rc::ptr_eq(&self.page, &other.page) }
}

fn look_for(name: &str, known: &FxHashMap<String, Person>) {
    match known.get(name) { Some(person) => Places::shared().open_person(person.clone()), None => Places::shared().search(name) }
}

#[track_caller]
fn fact_line(fact: &TitleFact) -> El {
    let (name, value): (Rc<str>, Rc<str>) = (fact.name.as_str().into(), fact.value.as_str().into());
    part(move |cx| {
        let theme = cx.theme();
        vstack(3.0, els![text(name.clone()).lettering(14.0, Regular).fg(theme.muted), text(value.clone()).lettering(16.0, Medium).fg(theme.text).fixed(false, true)]).align(H::Leading)
            .says(Says { is_whole: true, ..Says::default() })
    })
}

#[track_caller]
fn named(name: String, people: &Rc<[String]>, known: &People) -> El {
    let (people, known) = (people.clone(), known.clone());
    part(move |cx| {
        let theme = cx.theme();
        let chips = for_each(people.iter().cloned(), |person| person.clone(), |person| {
            let (words, hint, known) = (person.clone(), About::hint(known.contains_key(&person)), known.clone());
            chip(words, false, move || look_for(&person, &known)).accessibility_hint(hint)
        });
        vstack(8.0, els![
            text(name.as_str()).lettering(14.0, Regular).fg(theme.muted).says(Says { role: Some(Role::Heading), ..Says::default() }),
            custom(Wrap { gap: 6.0, line_gap: 2.0 }, chips),
        ]).align(H::Leading)
    })
}
