//! A year in a few pictures, that one goes through with a tap or the arrow keys. Nothing goes on by itself.

use std::sync::Arc;

use pplay_draw::Renderer;
use pplay_logic::letterboxd::{LetterboxdFilm, LetterboxdWords};
use pplay_logic::past::{PastWords, Year, YearPage as YearLogic, YearPart, YearRoom, YearShare as ShareLogic, YearTitle, YearWall, YearWords};
use pplay_pictures::Drawing;
use pplay_soft::Soft;
use pplay_ui::stage::Stage as Offscreen;
use pplay_window::FileWish;

use crate::past::{year_poster, year_tones};
use crate::prelude::*;

/// A year in a few pictures, that one goes through with a tap or the arrow keys. Nothing goes on by itself.
pub struct YearPage { pub number: i64, pub is_on_screen: bool }

impl View for YearPage {
    fn body(&self, cx: &mut Cx) -> El {
        let (core, is_on_screen, measures, theme, is_still) = (Core::shared(), self.is_on_screen, cx.measures(), cx.theme(), cx.reduces_motion());
        let page = cx.keep(|| YearLogic::new(self.number));
        let year = page.year();
        let part_now = page.part();
        let limit = if measures.kind() == MeasuresKind::Phone { INF } else { 900.0 };

        let capsules = page.place().map(|(place, total)| {
            hstack(5.0, (0..total).map(|at| Shape::Capsule.fill(Tone::WHITE.opacity(if at <= place { 0.95 } else { 0.3 })).height(3.0).fill_width(H::Center).id(at)).collect())
                .animation(Motion::quick(is_still), place).accessibility_hidden(true)
        });
        let head = hstack(14.0, els![capsules]).flex(Flexible { max_w: Some(limit), min_h: Some(44.0), ..flexible() }).in_margins();

        let (go_left, go_right) = (page.clone(), page.clone());
        let body = if let Some(year) = year.clone() {
            let page_room = page.clone();
            geometry(move |area, _| {
                let room = YearRoom { room: area.size, has_wide_hero: measures.has_wide_hero() };
                let (tap_page, year_view) = (page_room.clone(), year.clone());
                let is_there = page_room.is_there(part_now);
                let slide = YearPicturePage { part: part_now, year: year_view.clone(), room, is_there }.el()
                    .transition(Transition::Opacity)
                    .animation((!is_still).then(|| Animation::ease_out(0.25)), part_now);
                let spoken = (part_now != YearPart::Wall).then(|| YearWords::sentence(part_now, &year_view));
                let slide = match spoken { Some(sentence) => slide.says(Says { label: Some(sentence.into()), is_whole: true, ..Says::default() }), None => slide };
                let width = area.size.w;
                slide.frame(area.size.w, area.size.h).content_shape(Shape::RECT).on_tap_at(1, move |at| { tap_page.tap(at.x, width); })
            }).flex(Flexible { max_w: Some(limit), ..flexible() })
        } else if page.is_empty() {
            notice(Icon::Stats, tr!("Nothing watched yet"), tr!("Every film and episode you finish comes together here, month by month."), els![]).padding(24.0).fill_all(Align::CENTER)
        } else {
            spacer(0.0)
        };

        let tones: Vec<Color> = year_tones(year.as_ref().and_then(|year| year.first(part_now))).into_iter().map(Into::into).collect();
        let ground = fill(linear(&tones, Unit::TOP, Unit::BOTTOM)).background(color(Color::BLACK)).animation((!is_still).then(|| Animation::ease_out(0.3)), part_now).accessibility_hidden(true);
        let keys = is_on_screen.then(|| zstack(els![
            empty().on_shortcut(Shortcut::new(Key::Left), move || { go_left.go(-1); }),
            empty().on_shortcut(Shortcut::new(Key::Right), move || { go_right.go(1); }),
        ]).accessibility_hidden(true));

        let (read_page, arrive_page, tint_year) = (page.clone(), page.clone(), year.clone());
        let bar_tone = year.as_ref().map(|year| year_tones(year.first(part_now))[0]);
        let has_year = year.is_some();
        vstack(0.0, els![head, body]).pad_top(if measures.has_top_bar() { measures.top() } else { 0.0 }).pad_bottom(measures.below())
            .fill_all(Align::TOP).fg(Tone::WHITE).env(&THEME, theme.on_film())
            .background(ground).background(keys.unwrap_or_else(empty))
            .escapes(Some(Rc::new(|| Places::shared().go_back())), is_on_screen)
            .task_id((is_on_screen, core.phase.get() == Phase::Ready), move || { let read_page = read_page.clone(); async move { if is_on_screen { read_page.read(Core::shared()).await } } })
            .task_id((part_now, is_on_screen && has_year), move || {
                let (tint_year, arrive_page) = (tint_year.clone(), arrive_page.clone());
                async move {
                    if !is_on_screen || !has_year { return }
                    Look::shared().is_over_artwork.set(true);
                    millis(200).await;
                    if let Some(poster) = tint_year.as_ref().and_then(|year| year.first(part_now)).and_then(|title| title.title.poster.as_ref()) {
                        Look::shared().tint.set(Pictures::shared().known_tint(Some(poster)));
                    }
                    arrive_page.arrive(part_now);
                }
            })
            .on_change_initial(is_on_screen.then_some(bar_tone).flatten(), |_, tone| Look::shared().bar_tone.set(*tone))
            .on_disappear(|| Look::shared().bar_tone.set(None))
    }
}

struct YearPicturePage { part: YearPart, year: Arc<Year>, room: YearRoom, is_there: bool }

impl View for YearPicturePage {
    fn body(&self, cx: &mut Cx) -> El {
        let (theme, is_still, scale) = (cx.theme(), cx.reduces_motion(), cx.display_scale());
        let (width, part, is_there) = (self.room.width(), self.room.part(), self.is_there);
        let rises = move |el: El, place: usize| {
            el.opacity(if is_there { 1.0 } else { 0.0 })
                .offset(0.0, if is_there || is_still { 0.0 } else { 16.0 })
                .animation((!is_still).then(|| Animation::ease_out(0.35).delay(0.06 * place as f64)), is_there)
        };
        let quiet = |words: String| text(words).lettering(17.0, SemiBold).fg(theme.muted);
        let content = match self.part {
            YearPart::Start => els![
                rises(mark(70.0 * part, Tone::WHITE, Tone::WHITE.opacity(0.45)), 0),
                rises(big_title(YearWords::name(self.year.number), 72.0 * part, width, false), 1),
                rises(quiet(tr!("A look back at what you watched")), 2),
            ],
            YearPart::Numbers => {
                let items: Vec<El> = PastWords::figures_of(self.year.films(), self.year.series()).into_iter().enumerate().map(|(place, figure)| {
                    let mut count = CountedNumber::new(figure.value);
                    count.seconds = 0.7;
                    count.most = 12;
                    count.delay = 0.06 * place as f64;
                    count.is_wanted = is_there;
                    rises(vstack(0.0, els![
                        count.el().title_lettering(130.0 * part).line_limit(1).minimum_scale_factor(0.5),
                        text(figure.name).lettering(24.0, Bold),
                    ]).align(H::Leading), place)
                }).collect();
                let row = if self.room.is_across() { hstack(60.0, items).align(V::Top) } else { vstack(16.0 * part, items).align(H::Leading) };
                els![row, YearWords::diary(&self.year).map(|diary| rises(text(diary).lettering(14.0, Regular).fg(theme.muted), 2))]
            }
            YearPart::Month => match self.year.fullest() {
                Some((month, titles)) => {
                    let fan_size = self.room.in_fan();
                    let fan = year_fan(&titles, fan_size, is_there, is_still);
                    let words = |w: f64| vstack(16.0 * part, els![
                        rises(quiet(tr!("Your fullest month")), 0),
                        rises(big_title(YearWords::month(month), 60.0 * part, w, false), 1),
                        rises(text(tr!("%lld titles", count = titles.len())).lettering(20.0, Bold), 2),
                    ]).align(H::Leading);
                    if self.room.is_across() {
                        let fan_w = fan_size.w * 2.3;
                        els![hstack(40.0, els![words((width - fan_w - 40.0).max(120.0)).fill_width(H::Leading), fan.width(fan_w)])]
                    } else {
                        els![fan.fill_width(H::Center).pad_bottom(14.0 * part), words(width)]
                    }
                }
                None => els![],
            },
            YearPart::Most => {
                let items: Vec<El> = self.year.most().iter().enumerate().map(|(place, title)| {
                    let poster = self.room.of_most(place);
                    rises(vstack(6.0, els![
                        year_poster(title, poster),
                        text(PastWords::time(title.seconds).unwrap_or_default()).lettering(if place == 0 { 20.0 } else { 15.0 }, Bold).line_limit(1).minimum_scale_factor(0.6).width_at(poster.w, H::Leading),
                        self.room.is_wide().then(|| text(title.title.name.as_str()).lettering(15.0, Regular).fg(theme.muted).line_limit(1).width_at(poster.w, H::Leading)),
                    ]).align(H::Leading), place + 1)
                }).collect();
                els![
                    rises(big_title(tr!("Most of your time"), 42.0 * part, width, false), 0),
                    hstack(12.0, items).align(V::Bottom),
                    rises(quiet(tr!("All the time since you began each of them")), 4),
                ]
            }
            YearPart::Ends => match self.year.ends() {
                Some((first, last)) => {
                    let poster = self.room.of_ends();
                    let items: Vec<El> = [(tr!("The first film"), first), (tr!("The last title"), last)].into_iter().enumerate().map(|(place, (label, title))| {
                        rises(vstack(4.0, els![
                            year_poster(title, poster).pad_bottom(6.0),
                            text(label).lettering(18.0, Bold),
                            text(LetterboxdWords::day(&title.day).unwrap_or_default()).lettering(15.0, Regular).fg(theme.muted),
                        ]).align(H::Leading).line_limit(2).minimum_scale_factor(0.8).width_at(poster.w, H::Leading), place + 1)
                    }).collect();
                    els![rises(big_title(tr!("First and last"), 48.0 * part, width, false), 0), hstack(16.0, items).align(V::Top)]
                }
                None => els![],
            },
            YearPart::Stars => match self.year.starred() {
                Some(title) => {
                    let poster = self.room.of_stars();
                    let words = |w: f64| vstack(16.0 * part, els![
                        rises(quiet(tr!("Your most stars")), 1),
                        rises(big_title(title.title.name.clone(), 42.0 * part, w, false), 2),
                        rises(hstack(12.0, els![text(LetterboxdFilm::stars(title.rating.unwrap_or(0.0))).lettering(26.0, Bold), quiet(tr!("On Letterboxd"))]), 3),
                    ]).align(H::Leading);
                    if self.room.is_across() {
                        els![hstack(40.0, els![rises(year_poster(title, poster), 0), words((width - poster.w - 40.0).max(120.0))])]
                    } else {
                        els![rises(year_poster(title, poster), 0), words(width)]
                    }
                }
                None => els![],
            },
            YearPart::Wall => {
                let titles = YearWall::titles(&self.year);
                let head = rises(vstack(4.0, els![
                    big_title(YearWords::name(self.year.number), 42.0 * part, width, false),
                    text(YearWords::count(&self.year)).lettering(17.0, Bold),
                    YearWords::diary(&self.year).map(|diary| text(diary).lettering(14.0, Regular).fg(theme.muted)),
                ]).align(H::Leading).says(Says { label: Some(YearWords::sentence(YearPart::Wall, &self.year).into()), is_whole: true, ..Says::default() }), 0);
                let (year_for_share, titles_vec) = (self.year.clone(), titles.to_vec());
                let wall = geometry(move |space, _| {
                    let grid = YearWall::new(titles_vec.len(), size(width.max(1.0), (space.size.h - 66.0).max(60.0)));
                    let rows: Vec<El> = titles_vec.chunks(grid.columns).enumerate().map(|(row_at, chunk)| {
                        hstack(YearWall::GAP, chunk.iter().enumerate().map(|(at, title)| year_poster(title, grid.poster).id(at)).collect())
                            .opacity(if is_there { 1.0 } else { 0.0 })
                            .offset(0.0, if is_there || is_still { 0.0 } else { 12.0 })
                            .animation((!is_still).then(|| Animation::ease_out(0.2).delay((0.04 * row_at as f64).min(0.24))), is_there)
                            .id(row_at)
                    }).collect();
                    let (share_year, share_theme, share_poster) = (year_for_share.clone(), (*theme).clone(), grid.poster);
                    let save_button = ThemeButton::new(ButtonLook::HeroMain).height(50.0).padding(26.0).pill()
                        .button(move || save_year_share(share_year.clone(), share_theme.clone(), share_poster, scale), caption(tr!("Save"), Icon::Send, 20.0));
                    vstack(16.0, els![vstack(YearWall::GAP, rows).align(H::Leading).accessibility_hidden(true), save_button]).align(H::Leading)
                });
                els![head, wall]
            }
        };
        vstack(16.0 * part, content).align(H::Leading).pad_x(24.0).pad_y(10.0)
            .frame_at(self.room.room.w, self.room.room.h, Align::LEADING).text_up_to(TextSize::XX_LARGE)
    }
}

fn year_fan(titles: &[&YearTitle], poster: Size, is_there: bool, is_still: bool) -> El {
    let is_open = is_there || is_still;
    zstack(titles.iter().take(3).enumerate().map(|(place, title)| {
        let side = [0.0, -1.0, 1.0][place];
        year_poster(title, poster)
            .rotation(if is_open { 7.0 * side } else { 0.0 })
            .offset(if is_open { poster.w * 0.5 * side } else { 0.0 }, 0.0)
            .z_index(-(place as f64))
            .id(place)
    }).collect()).animation((!is_still).then(|| Animation::spring(0.45, 0.2)), is_there)
}

fn save_year_share(year: Arc<Year>, theme: Theme, poster: Size, scale: f64) {
    let Some(window) = MainWindow::shared().window() else { return };
    let wish = FileWish { title: YearWords::name(year.number), name: Some(format!("{}.png", YearWords::name(year.number))), kinds: vec![("PNG".into(), vec!["png".into()])], ..FileWish::default() };
    let asked = pplay_window::ask_where_to_save(&window, wish);
    spawn(async move {
        let Some(target) = asked.await else { return };
        let wall = ShareLogic::wall(&year);
        let title_text = YearWords::name(year.number);
        let count_text = YearWords::count(&year);
        let tones: Vec<Color> = year_tones(year.titles().first()).into_iter().map(Into::into).collect();
        let tiles: Vec<_> = YearWall::titles(&year).iter().map(|one| {
            let cut = Cut::poster(poster, scale, &theme);
            let cached = one.title.poster.as_ref().and_then(|url| Pictures::shared().ready(Some(url), &cut));
            (cached, Drawing::new(&one.title))
        }).collect();
        let mut stage = Offscreen::scaled(ShareLogic::SIZE, ShareLogic::SCALE, move |_| {
            let rows: Vec<El> = tiles.chunks(wall.columns).map(|chunk| {
                hstack(YearWall::GAP, chunk.iter().map(|(cached, drawing)| match cached {
                    Some(picture) => image(picture.clone(), scale).frame(wall.poster.w, wall.poster.h).clip_shape(Shape::rounded(theme.poster_corner.min(6.0))),
                    None => drawn_art(drawing, wall.poster).clip_shape(Shape::rounded(theme.poster_corner.min(6.0))),
                }).collect())
            }).collect();
            let head = hstack(0.0, els![
                big_title(title_text.clone(), 46.0, ShareLogic::SIZE.w - 2.0 * ShareLogic::SIDE - 70.0, false),
                spacer(0.0),
                mark(34.0, Tone::WHITE, Tone::WHITE.opacity(0.45)),
            ]).align(V::Top);
            vstack(0.0, els![
                head,
                text(count_text.as_str()).lettering(18.0, Bold).pad_top(4.0),
                spacer(16.0),
                vstack(YearWall::GAP, rows).align(H::Leading),
                spacer(0.0),
            ]).align(H::Leading).fg(Tone::WHITE).pad_x(ShareLogic::SIDE).pad_y(ShareLogic::EDGE)
                .frame_at(ShareLogic::SIZE.w, ShareLogic::SIZE.h, Align::TOP_LEADING)
                .back(linear(&tones, Unit::TOP, Unit::BOTTOM), Shape::RECT)
                .env(&THEME, theme.clone())
        });
        stage.pass(0.05);
        let mut soft = Soft::new();
        soft.draw(&stage.scene);
        blocking(move || { let _ = soft.save(&target); }).await;
    });
}
