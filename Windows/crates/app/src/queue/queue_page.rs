//! The films that are lined up, to play them, move them and take them out.

use pplay_logic::library::Keeping;
use pplay_logic::queue::FilmQueue;

use crate::home::home_section;
use crate::prelude::*;
use crate::title::{HasTitleMenu, can_play};

pub struct QueuePage {}

/// How high the line of a film is.
const LINE: f64 = 88.0;

fn unqueue(ids: impl IntoIterator<Item = String>) { Keeping::shared().unqueue(&ids.into_iter().collect(), FilmQueue::shared(), Core::shared()) }

impl View for QueuePage {
    fn body(&self, cx: &mut Cx) -> El {
        let (queue, margin, is_still, opens) = (FilmQueue::shared(), cx.measures().margin(), cx.reduces_motion(), (*cx.env(&OPEN_TITLE)).clone());
        let films = queue.films();
        let content = match films.first().cloned() {
            Some(first) => {
                let count = films.len();
                let lines = films.iter().enumerate().map(|(place, film)| (film.id.clone(), queued_film(film, place, count, is_still, opens.clone()))).collect();
                let (moved, all) = (films.clone(), films.clone());
                els![
                    can_play(&first).then(|| ThemeButton::new(ButtonLook::Main).height(50.0).padding(26.0).button(move || Stage::shared().play(&first, PlayWishes::default(), Core::shared()), caption(tr!("Play"), Icon::Play, 21.0)).pad_x(margin)),
                    card(vec![order_list(LINE, lines, move |from, to| with_animation(Motion::page(is_still), || queue.move_to(&moved[from].id, to)))]),
                    (count > 2).then(|| word_button(tr!("Clear the queue"), 16.0, move || unqueue(all.iter().map(|film| film.id.clone()))).pad_x(margin)),
                    remark(tr!("When a film ends, the next one here plays. Each leaves the queue once it starts. Drag a film to move it.")),
                ]
            }
            None => els![
                notice(Icon::Rows, tr!("Nothing in your queue"), tr!("Right-click any film and choose “Add to queue”. The films then play one after the other."),
                    els![ThemeButton::new(ButtonLook::Main).height(50.0).fills().button(|| Places::shared().show(Place::Home), text(tr!("Find something")))]).pad_x(24.0).pad_top(60.0),
            ],
        };
        NamedPage { go_back: Some(Rc::new(|| Places::shared().go_back())), ..NamedPage::new(tr!("Queue"), content) }.el()
    }
}

fn queued_film(film: &TitleRef, place: usize, count: usize, is_still: bool, opens: OpenTitle) -> El {
    let (name, moved, opened, gone) = (film.name.clone(), film.id.clone(), film.clone(), film.id.clone());
    let items = move || {
        let to = |name: String, to: usize| { let id = moved.clone(); MenuItem::new(name, move || with_animation(Motion::page(is_still), || FilmQueue::shared().move_to(&id, to))) };
        let mut items = Vec::new();
        if place > 0 { items.extend([to(tr!("Move to the top"), 0), to(tr!("Move up"), place - 1)]) }
        if place + 1 < count { items.extend([to(tr!("Move down"), place + 1), to(tr!("Move to the end"), count - 1)]) }
        items
    };
    let (moves, film) = (tr!("Move %@", name), film.clone());
    part(move |cx| {
        let (theme, moves, opens, opened, gone) = (cx.theme(), moves.clone(), opens.clone(), opened.clone(), gone.clone());
        let muted = theme.muted;
        hstack(0.0, els![
            menu(items.clone(), move |cx, is_open| PlainPress::PRESS.face(cx, icon(Icon::Grip, 20.0).fg(muted).frame(50.0, 54.0).content_shape(Shape::RECT), is_open)
                .says(Says { label: Some(moves.as_str().into()), role: Some(Role::Button), is_whole: true, ..Says::default() })).disabled(count < 2),
            hstack(14.0, els![
                TitlePicture::new(film.clone(), size(48.0, 72.0)).shape(ArtShape::SmallStill).without_name(),
                vstack(2.0, els![
                    text(film.name.clone()).lettering(16.0, Medium).fg(theme.text).line_limit(3),
                    (place == 0).then(|| text(tr!("Plays next")).lettering(14.0, Regular).fg(theme.muted)),
                ]).align(H::Leading).text_align(H::Leading).fill_width(H::Leading),
            ]).pad_y(8.0).content_shape(Shape::RECT).press_button(move || opens.open(opened.clone(), None)),
            icon_button(tr!("Remove %@ from the queue", film.name), Icon::Close, 20.0, move || unqueue([gone.clone()])).fg(theme.muted).pad_trailing(4.0),
        ]).height(LINE).overlay_at(Align::TOP, if place > 0 { rule() } else { empty() })
    })
}

/// The queue as a row of Home. By itself, so that a new film in it doesn't draw all of Home again.
pub struct QueueRow;

impl View for QueueRow {
    fn body(&self, cx: &mut Cx) -> El {
        let (films, size) = (FilmQueue::shared().films(), cx.measures().poster());
        if films.is_empty() { return empty() }
        let cards = for_each(films.iter(), |film| film.id.clone(), |film| { let poster = Poster::from(film); poster_card(&poster, size).title_menu(&poster) });
        home_section(tr!("Your queue"), strip(cards)).open(|| Places::shared().push(PageStep::Queue)).el()
    }
    fn same(&self, _: &Self) -> bool { true }
}
