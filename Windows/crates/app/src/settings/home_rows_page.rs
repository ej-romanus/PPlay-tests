//! What Home leads with, which rows it has, and in what order.

use pplay_logic::home::{HomeOrder, HomeShelf, HomeShown, Row, Unwanted};

use crate::prelude::*;

/// What Home leads with, which rows it has, and in what order.
pub struct HomeRowsPage { pub go_back: Option<Act> }

impl View for HomeRowsPage {
    fn body(&self, cx: &mut Cx) -> El {
        let (core, shelf, is_still) = (Core::shared(), HomeShelf::shared(), cx.reduces_motion());
        let order = shelf.order.get();
        let usual = HomeShown::usual_rows(core);
        let rows = order.sorted(usual.clone());
        let is_last = rows.iter().filter(|row| !order.hidden.contains(&row.id)).count() < 2;

        let top_card = card(ruled([
            choice_line(tr!("At the top"), None, vec![false, true], flag(|order| order.leads_with_new, |order, on| order.leads_with_new = on),
                        |is_new| if *is_new { tr!("Something new") } else { tr!("What you were watching") }),
            switch_line(flag(|order| order.shows_library, |order, on| order.shows_library = on),
                        line_words(tr!("Waiting in your library"), tr!("A row of what you kept and haven’t started"))),
            switch_line(flag(|order| order.shows_coming, |order, on| order.shows_coming = on),
                        line_words(tr!("Coming this week"), tr!("The next episodes of the series in your library"))),
            switch_line(flag(|order| order.shows_made, |order, on| order.shows_made = on),
                        line_words(tr!("PPlay’s own rows"), tr!("More to discover, for as long as you scroll"))),
        ]));

        let addon_rows = if rows.is_empty() {
            els![message(Icon::Rows, tr!("No rows yet"), tr!("They come from your add-ons.")).in_margins()]
        } else {
            let row_ids: Vec<String> = rows.iter().map(|row| row.id.clone()).collect();
            let lines: Vec<(String, El)> = rows.iter().enumerate().map(|(place, row)| {
                let is_shown = !order.hidden.contains(&row.id);
                (row.id.clone(), row_item(row, place, rows.len(), is_shown, is_last, usual.clone(), is_still))
            }).collect();
            let usual_move = usual.clone();
            let list = order_list(54.0, lines, move |from, to| {
                if let Some(id) = row_ids.get(from) { move_row(id, to, usual_move.clone(), is_still) }
            });
            els![
                card(vec![list]),
                remark(tr!("Drag a row to move it. What you were watching always comes before them.")),
                (!order.has_usual_rows()).then(|| ThemeButton::new(ButtonLook::Quiet).button(|| change(|order| { order.ids.clear(); order.hidden.clear() }), text(tr!("The usual order"))).in_margins()),
            ]
        };

        NamedPage { go_back: self.go_back.clone(), ..NamedPage::new(tr!("Home"), els![
            top_card,
            row_head(tr!("From your add-ons")).el(),
            addon_rows,
            unwanted_list(),
        ]) }.el()
    }
}

fn flag(read: impl Fn(&HomeOrder) -> bool + 'static, write: impl Fn(&mut HomeOrder, bool) + 'static) -> Bind<bool> {
    Bind::new(move || HomeShelf::shared().order.with(|order| read(order)), move |on| change(|order| write(order, on)))
}

fn change(edit: impl FnOnce(&mut HomeOrder)) {
    let shelf = HomeShelf::shared();
    let mut order = shelf.order.peek();
    edit(&mut order);
    shelf.arrange(order);
}

fn move_row(id: &str, to: usize, usual: Vec<Row>, is_still: bool) {
    let shelf = HomeShelf::shared();
    let mut order = shelf.order.peek();
    order.move_row(id, to, usual);
    with_animation(Motion::page(is_still), || shelf.arrange(order));
}

fn row_item(row: &Row, place: usize, count: usize, is_shown: bool, is_last: bool, usual: Vec<Row>, is_still: bool) -> El {
    let (id, name) = (row.id.clone(), row.name.clone());
    part(move |cx| {
        let theme = cx.theme();
        let (menu_id, menu_usual) = (id.clone(), usual.clone());
        let grip = menu(move || {
            let mut items = Vec::new();
            if place > 0 {
                let (top_id, top_usual) = (menu_id.clone(), menu_usual.clone());
                items.push(MenuItem::new(tr!("Move to the top"), move || move_row(&top_id, 0, top_usual.clone(), is_still)));
                let (up_id, up_usual) = (menu_id.clone(), menu_usual.clone());
                items.push(MenuItem::new(tr!("Move up"), move || move_row(&up_id, place - 1, up_usual.clone(), is_still)));
            }
            if place + 1 < count {
                let (down_id, down_usual) = (menu_id.clone(), menu_usual.clone());
                items.push(MenuItem::new(tr!("Move down"), move || move_row(&down_id, place + 1, down_usual.clone(), is_still)));
                let (end_id, end_usual) = (menu_id.clone(), menu_usual.clone());
                items.push(MenuItem::new(tr!("Move to the end"), move || move_row(&end_id, count - 1, end_usual.clone(), is_still)));
            }
            items
        }, move |_, _| icon(Icon::Grip, 20.0).fg(theme.muted).frame(50.0, 54.0).content_shape(Shape::RECT))
            .disabled(count < 2)
            .accessibility_label(tr!("Move %@", name));
        let toggle_id = id.clone();
        let show = Bind::new(move || !HomeShelf::shared().order.with(|order| order.hidden.contains(&toggle_id)), {
            let toggle_id = id.clone();
            move |on| change(|order| { if on { order.hidden.remove(&toggle_id); } else { order.hidden.insert(toggle_id.clone()); } })
        });
        let switch = switch_line(show, text(name.as_str()).opacity(if is_shown { 1.0 } else { 0.6 }))
            // Home without any row would look broken.
            .disabled(is_shown && is_last)
            .pad_leading(-14.0);
        vstack(0.0, els![(place > 0).then(rule), hstack(0.0, els![grip, switch])]).content_shape(Shape::RECT)
    })
}

fn unwanted_list() -> El {
    part(|cx| {
        let (theme, is_still, unwanted) = (cx.theme(), cx.reduces_motion(), Unwanted::shared());
        let titles = unwanted.titles();
        if titles.is_empty() { return empty() }
        let rows = titles.iter().map(|title| {
            let (id, name, note) = (title.id.clone(), title.name.clone(), title.kind_and_years());
            let remove_id = id.clone();
            hstack(10.0, els![
                line_words(name.clone(), note).fill_width(H::Leading),
                text(tr!("Suggest again")).lettering(15.0, SemiBold).fg(theme.ink).min_height(44.0).content_shape(Shape::RECT)
                    .press_button(move || with_animation(Motion::page(is_still), || Unwanted::shared().remove(&remove_id)))
                    .accessibility_label(tr!("Suggest %@ again", name)),
            ]).pad_x(14.0).pad_y(6.0).id(id)
        });
        vstack(13.0, els![
            row_head(tr!("Not interested")).el(),
            card(ruled(rows)),
            remark(tr!("Home and “More like this” leave these out. Search still finds them.")),
        ]).align(H::Leading)
    })
}
