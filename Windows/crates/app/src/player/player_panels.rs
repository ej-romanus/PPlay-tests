//! The panel that is open. What is beside it is in `PlayerControls`: a click there closes it, or opens another one at once.

use pplay_logic::player::controls::{PlayerLayout, PlayerPanel, SplitLine as Split};

use crate::player::*;
use crate::prelude::*;

pub struct PlayerPanels { pub state: Rc<PlayerState>, pub layout: PlayerLayout }

impl PlayerPanels {
    fn panel(&self, open: PlayerPanel) -> El {
        let (state, layout) = (self.state.clone(), self.layout);
        let note = state.showing.as_ref().and_then(|showing| showing.title.with(|title| title.as_ref().map(|title| PlayerPanel::kept(title.is_series()))));
        match open {
            PlayerPanel::Speed => SpeedBar { state, layout }.el(),
            PlayerPanel::Tracks => TracksPanel { state, layout, note }.el(),
            PlayerPanel::Sound => SoundPanel { state, layout }.el(),
            PlayerPanel::SecondSubtitles => SecondSubtitlesPanel { state, layout }.el(),
            PlayerPanel::Timing => TimingBar { state, layout }.el(),
            PlayerPanel::MoveSubtitles => SubtitleMover { state, layout }.el(),
            PlayerPanel::Letters => LettersPanel { state, layout }.el(),
            PlayerPanel::Picture => PicturePanel { state, layout, note }.el(),
            PlayerPanel::MorePicture => MorePicturePanel { state, layout, note }.el(),
            PlayerPanel::Colours => ColoursBar { state, layout }.el(),
            PlayerPanel::Glow => GlowBar { state, layout }.el(),
            PlayerPanel::Trial => TrialBar { state, layout }.el(),
            PlayerPanel::Kept => KeptPanel { state, layout }.el(),
            PlayerPanel::Steps => StepsPanel { state, layout }.el(),
            PlayerPanel::Sleep => SleepBar { state, layout }.el(),
            PlayerPanel::Chapters => ChaptersPanel { state, layout }.el(),
            PlayerPanel::Moment => MomentBar { state, layout }.el(),
            PlayerPanel::Buttons => ButtonsPanel { state, layout }.el(),
            PlayerPanel::More => MorePanel { state, layout }.el(),
            PlayerPanel::FindSubtitles => FindSubtitlesPanel { state, layout }.el(),
            PlayerPanel::Shaders => ShadersPanel { state, layout, note }.el(),
            PlayerPanel::Episodes | PlayerPanel::UpNext | PlayerPanel::AddFilms => {
                let Some(showing) = state.showing.clone() else { return empty() };
                match open {
                    PlayerPanel::UpNext => UpNextPanel { state, showing, layout }.el(),
                    PlayerPanel::AddFilms => AddFilmsPanel { state, showing, layout }.el(),
                    _ => match (showing.title.get(), showing.details.get()) {
                        (Some(title), Some(details)) => EpisodesPanel { state, showing, title, details, layout }.el(),
                        _ => empty(),
                    },
                }
            }
        }
    }
}

impl View for PlayerPanels {
    fn body(&self, cx: &mut Cx) -> El {
        let (theme, open, is_still) = (cx.theme(), self.state.panel.get(), cx.reduces_motion());
        zstack(els![open.map(|open| {
            let way = open.way(&self.layout);
            let panel = self.panel(open);
            (if open == PlayerPanel::Tracks { panel } else { panel.env(&THEME, theme.on_panel()) })
                .transition(if is_still { Transition::Opacity } else { Transition::Opacity.and(Transition::Offset(way.0, way.1)) }).id(open.raw())
        })]).animation(Motion::quick(is_still), open)
    }
}

/// The line between the film as it was made and the film as it is shown. Its handle moves it.
pub struct SplitLine { pub state: Rc<PlayerState>, pub layout: PlayerLayout }

/// Beside the line, or nowhere if its side is too narrow for it.
fn label(words: String, width: f64, side: Align) -> El {
    let word = text(words).lettering(13.0, Bold).line_limit(1).fixed_size();
    fits(Some(Axis::Across), els![if side == Align::LEADING { word.pad_trailing(8.0) } else { word.pad_leading(8.0) }, color(Color::CLEAR).frame(0.0, 0.0)])
        .fg(Tone::WHITE).shadow(Color::BLACK.opacity(0.8), 3.0, 0.0, 0.0).flex(Flexible { min_w: Some(width.max(0.0)), max_w: Some(width.max(0.0)), align: side, ..flexible() })
        .allows_hit_testing(false).text_up_to(TextSize::XX_LARGE)
}

impl View for SplitLine {
    fn body(&self, cx: &mut Cx) -> El {
        let (model, layout, start) = (&self.state.model, self.layout, cx.keep(|| std::cell::Cell::new(None::<f64>)));
        let Some(split) = model.split.get() else { return empty() };
        let (x, top) = (layout.size.w * split, Split::words_y(&layout, under_labels(&layout, cx.text_size())));
        let (moves, steps, stops) = (self.state.clone(), self.state.clone(), self.state.clone());
        zstack(els![
            Shape::RECT.fill(Tone::WHITE).frame(2.0, layout.size.h).position(x, layout.size.h / 2.0).allows_hit_testing(false),
            label(tr!("As it was made"), x - 12.0, Align::TRAILING).position((x - 12.0) / 2.0, top),
            label(Split::now(&model.picture_now(), model.is_anime()), layout.size.w - x - 12.0, Align::LEADING).position((layout.size.w + x + 12.0) / 2.0, top),
            vstack(8.0, els![
                icon(Icon::Updown, 20.0).rotation(90.0).fg(Tone::BLACK).frame(48.0, 48.0).back(Tone::WHITE, Shape::Circle).content_shape(Shape::RECT)
                    .on_drag(DragSpec::after(0.0).global(), move |drag| match drag.phase {
                        DragPhase::Began | DragPhase::Moved => {
                            let from = start.get().unwrap_or(split);
                            start.set(Some(from));
                            moves.model.set_split(Some(Split::moved(from, drag.dx, &layout)));
                            moves.touch();
                        }
                        DragPhase::Ended | DragPhase::Cancelled => start.set(None),
                    })
                    .says(Says {
                        label: Some(tr!("Compare").into()), value: Some(Split::value(split).into()), role: Some(Role::Slider), is_whole: true,
                        adjusts: Some(Rc::new(move |is_more| steps.model.set_split(Some(split + if is_more { Split::STEP } else { -Split::STEP })))), ..Says::default()
                    }),
                icon_button(tr!("Stop comparing"), Icon::Close, 18.0, move || { stops.model.set_split(None); stops.touch() }).fg(Tone::WHITE).back(Tone::BLACK.opacity(0.6), Shape::Circle),
            ]).position(x, Split::handle_y(&layout)),
        ])
    }
}
