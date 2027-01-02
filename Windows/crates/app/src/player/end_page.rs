//! Once the film is over: what comes next, or what was watched and what there is to watch another time.

use pplay_logic::player::controls::{PlayerLayout, PlayerWords};
use pplay_logic::player::next::{AfterFilm, Ending, UpNextCard as Card};
use pplay_logic::title::{AlikeLibrary, AlikeTitle, MoreLikeThis, TitleWords};
use pplay_logic::shell::Showing;

use crate::player::{FILM_MUTED, PlayerState, film_button, with_next};
use crate::prelude::*;

/// One line after the other comes up a little, or all of them at once with less movement.
trait ComesUp { fn comes_up(self, place: usize, is_here: bool) -> El; }
impl ComesUp for El {
    #[track_caller]
    fn comes_up(self, place: usize, is_here: bool) -> El {
        part(move |cx| {
            let is_still = cx.reduces_motion();
            self.clone().opacity(if is_here { 1.0 } else { 0.0 }).offset(0.0, if is_here || is_still { 0.0 } else { 12.0 })
                .animation(Animation::ease_out(0.3).delay(if is_still { 0.0 } else { place as f64 * 0.06 }), is_here)
        })
    }
}

/// The artwork of what just ended, dark enough for words on its left.
#[track_caller]
fn end_backdrop(showing: Option<&Rc<Showing>>, layout: &PlayerLayout, is_here: bool) -> El {
    let black = |part: f64| Color::from(Tone::BLACK.opacity(part));
    zstack(els![
        color(Tone::BLACK),
        showing.and_then(|showing| showing.pictured()).map(|title| TitlePicture::new(title, layout.size).wide().shape(ArtShape::Plain).without_name().el()),
        fill(linear(&[black(0.86), black(0.62), black(0.3)], Unit::LEADING, Unit::TRAILING)),
        fill(linear(&[Color::CLEAR, black(0.7)], Unit::CENTER, Unit::BOTTOM)),
    ]).opacity(if is_here { 1.0 } else { 0.0 }).animation(Animation::ease_out(0.4), is_here)
}

/// From the left edge to the words.
fn lead(layout: &PlayerLayout) -> f64 { if layout.is_big() && !layout.is_tall() { 90.0 } else { layout.side() + 6.0 } }
fn name_size(layout: &PlayerLayout) -> f64 { if layout.is_big() { 62.0 } else { 40.0 } }

/// The way out of both pages, and that a click beside the buttons does nothing.
fn closes(el: El, layout: &PlayerLayout) -> El {
    el.fg(Tone::WHITE).text_up_to(TextSize::XXX_LARGE)
        .overlay_at(Align::TOP_TRAILING, film_button(tr!("Close"), Icon::Close, layout, || Stage::shared().close()).fg(Tone::WHITE).pad_trailing(layout.side() - 6.0).pad_top(layout.top()))
        .content_shape(Shape::RECT).on_tap(|| {})
}

/// The film is over, and what comes next waits for a click: the next episode, or a film of the queue, over the series' artwork, or first the question whether
/// anyone is still there.
pub struct EndPage { pub state: Rc<PlayerState>, pub layout: PlayerLayout }

impl View for EndPage {
    fn body(&self, cx: &mut Cx) -> El {
        let (layout, is_here, showing) = (self.layout, cx.state(|| false), self.state.showing.as_ref());
        let width = (layout.size.w - 2.0 * lead(&layout)).min(620.0);
        let label = with_next(showing, |next| Card::end_label(self.state.companion.is_asking(), next));
        let (here, said) = (is_here.get(), label.clone());
        let words = showing.and_then(|showing| showing.next.get().map(|next| self.words(showing, &next.covered(), label.clone(), width, here)));
        // It comes up through the last picture, as the page after a film does.
        closes(zstack(els![
            end_backdrop(showing, &layout, here),
            vstack(0.0, els![words, self.buttons().pad_top(if layout.is_big() { 26.0 } else { 18.0 }).comes_up(4, here)])
                .align(H::Leading).fixed(false, true).width_at(width, H::Leading).pad_leading(lead(&layout)).fill_width(H::Leading),
        ]), &layout).on_appear(move || { is_here.set(true); announce(&said) })
    }
}

impl EndPage {
    fn words(&self, showing: &Showing, episode: &Episode, label: String, width: f64, is_here: bool) -> Vec<El> {
        let layout = &self.layout;
        // The next season can be a title of its own.
        let film = showing.film_of(episode);
        let (is_film, details) = (film.is_some(), showing.details.get());
        let other = film.map(|film| film.name).or_else(|| showing.series_of(episode));
        let (has_other, logo) = (other.is_some(), details.as_ref().and_then(|details| details.logo.clone()));
        let finale = if has_other { None } else { details.as_ref().and_then(|details| TitleWords::finale(episode, details)) };
        let facts: Vec<String> = [Some(PlayerWords::spelled(&episode.label())), finale].into_iter().flatten().collect();
        els![
            text(label).lettering(16.0, Medium).fg(FILM_MUTED).comes_up(0, is_here),
            TitleName::new(other.unwrap_or_else(|| showing.about.with(|about| about.title.clone())), logo.filter(|_| !has_other), name_size(layout), width).el()
                .pad_top(12.0).pad_bottom(if layout.is_big() { 20.0 } else { 12.0 }).comes_up(1, is_here),
            (!is_film).then(|| text(facts.join(", ")).lettering(if layout.is_big() { 19.0 } else { 17.0 }, Bold).line_limit(2).comes_up(2, is_here)),
            episode.story().map(|story| text(story).lettering(16.0, Regular).line_spacing(2.5).fg(FILM_MUTED).line_limit(if layout.is_low() { 2 } else { 4 }).pad_top(9.0).comes_up(3, is_here)),
        ]
    }

    fn buttons(&self) -> El {
        let (state, is_compact) = (&self.state, self.layout.is_compact());
        let (next, again) = (state.companion.clone(), state.clone());
        let go_on = Card::end_button(state.companion.is_asking(), state.showing.as_ref().is_some_and(|showing| showing.goes_to_film()));
        let look = |look| { let button = ThemeButton::new(look).height(50.0).padding(22.0); if is_compact { button.fills() } else { button } };
        stack(if is_compact { Axis::Down } else { Axis::Across }, 10.0, Align::CENTER, els![
            look(ButtonLook::HeroMain).button(move || next.play_next(), caption(go_on, Icon::Play, 20.0)),
            look(ButtonLook::Film).button(move || { again.companion.up_next.dismiss(); again.model.play() }, caption(tr!("Watch again"), Icon::Refresh, 20.0)),
        ])
    }
}

/// Asks for what to watch next when it is time. It shows nothing, and is a view of its own because it follows the film's place.
pub struct AfterFilmFinder { pub state: Rc<PlayerState> }

impl View for AfterFilmFinder {
    fn body(&self, _: &mut Cx) -> El {
        let (state, model) = (&self.state, &self.state.model);
        let Some(showing) = state.showing.clone() else { return empty() };
        // Another episode follows, or it isn't known yet whether one does.
        let is_last = !state.companion.is_leaving.get() && showing.next.with(Option::is_none) && showing.details.with(Option::is_some);
        let is_soon = is_last && AfterFilm::is_soon(model.time.get(), model.duration.get());
        let (after, id) = (state.after.clone(), showing.title.with(|title| title.as_ref().map(|title| title.id.clone())));
        empty().task_id((is_soon, id), move || {
            let (after, showing) = (after.clone(), showing.clone());
            async move {
                let (Some(title), Some(details)) = (showing.title.peek(), showing.details.peek()) else { return };
                if !is_soon { return }
                let core = Core::shared();
                after.look(&title.id, async || {
                    let board: Vec<Poster> = core.board.peek_with(|board| board.iter().flat_map(|row| row.items.iter().cloned()).collect());
                    let found = AlikeLibrary::shared().titles(&AlikeTitle::of(&title, &details), &board).await;
                    MoreLikeThis::shown(&found, &core.seen_titles()).into_iter().cloned().collect()
                }).await;
            }
        })
    }
    fn same(&self, other: &Self) -> bool { Rc::ptr_eq(&self.state, &other.state) }
}

/// The film is over and nothing follows it: what was watched, and what there is to watch another time. A whole series that is finished gets a little more than a
/// film. It can come up during the credits already.
pub struct AfterPage { pub state: Rc<PlayerState>, pub layout: PlayerLayout, /// False while the credits stand still behind it.
    pub is_over: bool }

impl View for AfterPage {
    fn body(&self, cx: &mut Cx) -> El {
        let (layout, is_here, showing, is_over) = (self.layout, cx.state(|| false), self.state.showing.as_ref(), self.is_over);
        let video = showing.and_then(|showing| showing.title.with(|title| title.as_ref().and_then(|title| title.video.clone())));
        let ending = Ending::of(showing.and_then(|showing| showing.details.get()).as_deref(), video.as_deref());
        // Can be empty, without a connection.
        let (here, has_posters) = (is_here.get(), self.state.after.titles.with(|titles| !titles.is_empty()));
        let content = if layout.is_low() && ending != Ending::Watched && has_posters {
            // A low window has room for one line more, or for posters, and not always for both.
            fits(Some(Axis::Down), els![self.words(cx, &ending, true, here).pad_y(12.0), self.words(cx, &ending, false, here)])
        } else { self.words(cx, &ending, has_posters, here) };
        let said = if is_over { ending.spoken(&self.name()) } else { tr!("What to watch next") };
        let theme = cx.theme().on_panel();
        closes(zstack(els![end_backdrop(showing, &layout, here), content]), &layout).env(&THEME, theme).on_appear(move || { is_here.set(true); announce(&said) })
    }
}

impl AfterPage {
    fn name(&self) -> String { self.state.showing.as_ref().map(|showing| showing.about.with(|about| about.title.clone())).unwrap_or_default() }

    fn words(&self, cx: &mut Cx, ending: &Ending, has_posters: bool, is_here: bool) -> El {
        let (layout, is_low, is_big, again) = (self.layout, self.layout.is_low(), self.layout.is_big(), self.state.clone());
        let logo = self.state.showing.as_ref().and_then(|showing| showing.details.with(|details| details.as_ref().and_then(|details| details.logo.clone())));
        let words = ending.words();
        let facts = ending.facts().map(|facts| hstack(14.0, els![
            text(facts).lettering(if is_big { 19.0 } else { 17.0 }, Bold).line_limit(2),
            (ending.dots() > 0).then(|| season_dots(ending.dots(), is_here)),
        ]).pad_top(if is_low { 8.0 } else { 14.0 }).comes_up(2, is_here));
        let _ = cx;
        vstack(0.0, els![
            (!is_low || ending.is_finished()).then(|| text(words).lettering(16.0, Medium).fg(FILM_MUTED).pad_bottom(if is_low { 6.0 } else { 12.0 }).comes_up(0, is_here)),
            TitleName::new(self.name(), logo, if is_low && !is_big { 30.0 } else { name_size(&layout) }, (layout.size.w - 2.0 * lead(&layout)).min(620.0)).el().comes_up(1, is_here),
            facts,
            hstack(14.0, els![
                ThemeButton::new(ButtonLook::Film).height(if is_low { 44.0 } else { 50.0 }).padding(22.0).button(move || again.model.play(),
                    caption(if self.is_over { tr!("Watch again") } else { tr!("Back to the credits") }, if self.is_over { Icon::Refresh } else { Icon::Back }, 20.0)),
            ]).pad_top(if is_low { 12.0 } else { 22.0 }).comes_up(3, is_here),
            has_posters.then(|| vstack(if is_low { 8.0 } else { 14.0 }, els![
                text(tr!("More like this")).lettering(if is_big { 22.0 } else { 19.0 }, Bold).says(Says { role: Some(Role::Heading), ..Says::default() }),
                self.posters(if is_low { 104.0 } else if is_big { 160.0 } else { 118.0 }),
            ]).align(H::Leading).pad_top(if is_low { 16.0 } else if is_big { 54.0 } else { 40.0 }).comes_up(4, is_here)
                // They can come late, and then everything else is there already.
                .transition(Transition::Opacity)),
        ]).align(H::Leading).animation(Animation::ease_out(0.3), has_posters).fixed(false, true).pad_leading(lead(&layout)).fill_width(H::Leading)
    }

    fn posters(&self, width: f64) -> El {
        let (titles, trailing) = (self.state.after.titles.get(), lead(&self.layout));
        part(move |cx| {
            let gap = cx.theme().gap + 2.0;
            let row = lazy_hstack(gap, for_each(titles.iter().cloned(), |poster| poster.id.clone(), |poster| {
                let title = TitleRef::from(&poster);
                // The player closes first, and then the page opens below it.
                PosterView::new(Some(title.clone())).size(size(width, width * 1.5)).el().lift_button(move || { Stage::shared().close(); Places::shared().open_title(title.clone()) })
            })).align(V::Top).fixed(false, true).pad_trailing(trailing);
            scroll(Axis::Across, row).no_bar().spills().el()
        })
    }
}

/// One for each season, and they fill one after the other.
fn season_dots(count: i64, are_full: bool) -> El {
    part(move |cx| {
        let (accent, is_still) = (cx.theme().accent, cx.reduces_motion());
        hstack(7.0, for_each(0..count, |place| *place, |place| {
            Shape::Circle.fill(Tone::WHITE.opacity(0.3)).overlay(Shape::Circle.fill(accent).opacity(if are_full { 1.0 } else { 0.0 })).frame(9.0, 9.0)
                .scale(if are_full || is_still { 1.0 } else { 0.9 })
                // Once the line that they stand in is there.
                .animation(Animation::ease_out(0.2).delay(if is_still { 0.0 } else { 0.3 + place as f64 * 0.07 }), are_full)
        }))
    }).accessibility_hidden(true)
}
