//! The featured title on its card, with what can be done with it.

use crate::prelude::*;
use crate::title::{CalloutLine, TitlePlaceLine};
use pplay_logic::home::{HomeFeatured, HomeHero as HeroSizes, HomeTurn};
use pplay_logic::title::{CalloutFacts, Ratings, RatingsLibrary};

/// The featured title on its card, with what can be done with it. The rest of the card leads to its page.
#[derive(Clone)]
pub struct HomeHero {
    pub featured: HomeFeatured,
    pub can_play: bool,
    /// Off without a connection, when it isn't on the device either.
    pub is_here: bool,
    pub height: f64,
    pub open_downloads: Act,
    /// It is one of a few that a finger turns to.
    pub turns: bool,
    /// Tells the page how much room the words take.
    pub words: Rc<dyn Fn(f64)>,
}

impl HomeHero {
    fn art(&self, measures: &Measures) -> TitlePicture {
        TitlePicture::new(self.featured.title.clone(), size(measures.home_card(), self.height)).wide().shape(ArtShape::Card).anchor(HeroSizes::anchor(measures))
            .without_name().decided(!self.featured.is_deciding()).urgent()
    }

    /// Opens its page, which grows out of the card.
    fn open(&self, cx: &mut Cx, place: &CardPlace) -> Act {
        let (opens, theme, measures, me, place) = (cx.env(&OPEN_TITLE), cx.theme(), cx.measures(), self.clone(), place.clone());
        Rc::new(move || {
            let title = &me.featured.title;
            let origin = place.area().map(|area| PageOrigin {
                area, art: me.art(&measures).el(), corner: theme.card_corner(), poster: title.poster.clone(), title: Some(title.clone()), is_still: true,
                tint: PageOrigin::tint_of(title.poster.as_ref(), Look::shared()),
            });
            opens.open(title.clone(), origin)
        })
    }
}

impl View for HomeHero {
    fn body(&self, cx: &mut Cx) -> El {
        let (measures, place) = (cx.measures(), (*cx.keep(CardPlace::default)).clone());
        // With the title that it belongs to.
        let metacritic = cx.state(|| (String::new(), None::<String>));
        let (featured, title, open) = (&self.featured, self.featured.title.clone(), self.open(cx, &place));
        let (width, inset, id) = (HeroSizes::width(&measures), HeroSizes::inset(&measures), title.id.clone());

        let score = metacritic.with(|known| known.1.clone().filter(|_| known.0 == id)).or_else(|| HeroSizes::score(&id));
        let (facts, imdb) = (featured.facts(), featured.imdb());
        let has_facts = !facts.is_empty() || imdb.is_some() || score.is_some();
        let name = TitleName { on_there: Some(Rc::new(Intro::home_has_name)), ..TitleName::new(title.name.as_str(), featured.about.as_ref().and_then(|about| about.logo.clone()), HeroSizes::size(&measures), width) };
        let opens = open.clone();
        let words = vstack(0.0, els![
            name.el().accessibility_hint(tr!("Opens its page")).on_tap(move || opens()),
            // The new line comes in over the old one, as its facts can stand elsewhere.
            has_facts.then(|| zstack(els![Facts { facts, imdb: imdb.clone(), metacritic: score.clone() }.el().transition(Transition::Opacity).id(score.clone())]).align(Align::LEADING).pad_top(20.0)),
            // Whoever is in the middle of it doesn't need a reason to watch it.
            match featured.kept.as_ref().filter(|kept| kept.has_started()) {
                Some(kept) => TitlePlaceLine {
                    id: kept.line_id("card"), part: kept.title.progress, words: kept.left().unwrap_or_default(), spoken: kept.spoken_left().unwrap_or_default(), is_over_hero: true,
                }.el(),
                None => CalloutLine { rating: imdb.and_then(|imdb| imdb.parse().ok()), ..CalloutLine::new(title.clone()) }.el(),
            }.pad_top(12.0),
            featured.story().filter(|_| HeroSizes::has_story(&measures)).map(|story| {
                text(story).lettering(16.0, Medium).line_spacing(1.5).line_limit(3).text_align(H::Leading).fixed(false, true).pad_top(11.0)
            }),
            HomeButtons { featured: featured.clone(), can_play: self.can_play, is_here: self.is_here, place: place.clone(), open: open.clone(), open_downloads: self.open_downloads.clone() }.el().pad_top(18.0),
        ]).align(H::Leading).width_at(width, H::Leading).fixed(false, true).pad_leading(inset).pad_bottom(inset - 2.0);
        let tells = self.words.clone();
        let words = words.on_geometry_change(|geo| geo.size.h, move |high| tells(*high));
        let words = goes_ahead(words, self.turns, (measures.page() - measures.home_card()) / 2.0, measures.page(), cx.reduces_motion());

        let (asked, rated) = (title.clone(), title.clone());
        Hero { is_decided: !featured.is_deciding(), card: Some(measures.home_card()), anchor: HeroSizes::anchor(&measures), ..Hero::new(title, self.height, words) }.el()
            .env(&CARD_PLACE, Some(place)).content_shape(Shape::RECT).on_tap(move || open())
            .task_id(id.clone(), move || {
                let title = asked.clone();
                async move { CalloutFacts::shared().ask_within(&title, Duration::from_millis(250), || false).await }
            })
            .task_id(id, move || {
                let title = rated.clone();
                async move {
                    let ratings = RatingsLibrary::shared().ratings(&title).await;
                    let score = ratings.metacritic().map(str::to_owned);
                    if let Some(score) = &score { HeroSizes::keep_score(score, &title.id) }
                    with_animation(Motion::HANDING_OVER, || metacritic.set((title.id.clone(), score)));
                }
            })
    }
}

/// While a row of cards turns, the words on a card move a little further than the card, so that its picture seems to lie behind them.
/// They only go past the card's edge on the side that is out of sight.
/// - `is_wanted`: off for a card that is alone.
/// - `start`: where these words begin at rest, and `width` how far it is to the next card.
#[track_caller]
fn goes_ahead(words: El, is_wanted: bool, start: f64, width: f64, is_still: bool) -> El {
    let is_on = is_wanted && !is_still;
    words.visual_effect(move |area| Effect::default().offset(if is_on { HomeTurn::goes_ahead(area.in_scroll.x - start, width) } else { 0.0 }, 0.0))
}

#[derive(Clone)]
struct HomeButtons {
    featured: HomeFeatured,
    can_play: bool,
    is_here: bool,
    /// The card's.
    place: CardPlace,
    open: Act,
    open_downloads: Act,
}

impl HomeButtons {
    fn style(look: ButtonLook, padding: f64) -> ThemeButton { ThemeButton::new(look).height(HeroSizes::BUTTON).padding(padding).pill() }

    fn main(&self) -> El {
        let (style, featured) = (HomeButtons::style(ButtonLook::HeroMain, 24.0), self.featured.clone());
        if self.can_play && !self.is_here {
            let open = self.open_downloads.clone();
            style.button(move || open(), caption(tr!("Downloads"), Icon::Drop, 21.0)).accessibility_hint(tr!("Shows what plays without a connection"))
        } else if self.can_play {
            let (label, spoken) = (featured.play_label(), featured.spoken_play());
            style.button(move || Stage::shared().play(&featured.title, PlayWishes { about: Some(featured.film()), from_start: false }, Core::shared()), caption(label, Icon::Play, 21.0)).accessibility_label(spoken)
        } else {
            let open = self.open.clone();
            style.button(move || open(), caption(tr!("See details"), Icon::Info, 21.0))
        }
    }

    fn others(&self) -> El {
        let (open, name) = (self.open.clone(), &self.featured.title.name);
        let (_, spoken, hint) = HeroSizes::library_words(&self.featured);
        let show = if self.featured.in_library() { Icon::Check } else { Icon::Plus };
        let (featured, place) = (self.featured.clone(), self.place.clone());
        group(els![
            self.can_play.then(|| HomeButtons::style(ButtonLook::Hero, 24.0).button(move || open(), text(tr!("More info"))).accessibility_label(tr!("More about %@", &**name))),
            HomeButtons::style(ButtonLook::Hero, 0.0).button(move || { HeroSizes::keep(&featured, place.area(), Core::shared()); }, changing_icon(show, 21.0).min_width(HeroSizes::BUTTON))
                .says(Says { label: Some(spoken.into()), hint: (!hint.is_empty()).then(|| hint.into()), ..Says::default() }),
        ])
    }
}

impl View for HomeButtons {
    fn body(&self, cx: &mut Cx) -> El {
        let buttons = if cx.text_size().is_accessibility() {
            vstack(10.0, els![self.main(), hstack(HeroSizes::BETWEEN_BUTTONS, els![self.others()])]).align(H::Leading)
        } else {
            hstack(HeroSizes::BETWEEN_BUTTONS, els![self.main(), self.others()])
        };
        // The words on a button stay on one line, and beyond this they would be cut.
        buttons.animation(Motion::HANDING_OVER, self.is_here).text_up_to(TextSize::ACCESSIBILITY3)
    }
}
