//! The subtitles are moved with the pointer, sized by a corner, and made wider or narrower by a side, on a line that stands where they will.
//! The buttons do the same.

use pplay_draw::{Line, geom::point};
use pplay_logic::player::SubtitleKind;
use pplay_logic::player::controls::{MoverScene, PlayerLayout, PlayerPanel, SubtitleMover as Mover};
use pplay_logic::player::look::SubtitleLook;

use crate::player::{PlayerState, SubtitleBlock, bar_close, quiet, step_line, style_tiles};
use crate::prelude::*;

pub struct SubtitleMover { pub state: Rc<PlayerState>, pub layout: PlayerLayout }

/// What a hand and the buttons work on.
#[derive(Clone)]
struct Moving { state: Rc<PlayerState>, mover: State<Mover>, scene: MoverScene }

type Step = fn(&mut Mover, f64, &SubtitleLook, &MoverScene) -> Option<SubtitleLook>;

impl Moving {
    fn look(&self) -> SubtitleLook { self.state.model.choices.peek_with(|choices| choices.subtitle_look.clone()) }

    /// The film's player hears of it where that gives a look.
    fn does<R>(&self, work: impl FnOnce(&mut Mover, &SubtitleLook, &MoverScene) -> R) -> R {
        let (look, mut mover) = (self.look(), self.mover.peek());
        let result = work(&mut mover, &look, &self.scene);
        self.mover.set(mover);
        result
    }
    fn keeps(&self, work: impl FnOnce(&mut Mover, &SubtitleLook, &MoverScene) -> Option<SubtitleLook>) {
        if let Some(look) = self.does(work) { self.state.model.set_subtitle_look(look); self.state.touch() }
    }

    /// Also when something else took the pointer.
    fn follows(&self, drag: &Drag, moves: impl FnOnce(&mut Mover, &SubtitleLook, &MoverScene)) {
        match drag.phase {
            DragPhase::Began | DragPhase::Moved => self.does(moves),
            DragPhase::Ended | DragPhase::Cancelled => self.keeps(|mover, look, scene| mover.ends(look, scene)),
        }
    }

    fn step(&self, words: String, value: String, step: Step) -> El {
        let me = self.clone();
        step_line(words, value, move |by| me.keeps(|mover, look, scene| step(mover, by, look, scene)))
    }
}

/// A corner, which the pointer takes also from a little beside it.
fn handle(moving: &Moving, corner: Align, x: f64, y: f64) -> El {
    let moving = moving.clone();
    Shape::Circle.fill(Tone::WHITE).frame(13.0, 13.0).shadow(Color::BLACK.opacity(0.5), 2.0, 0.0, 0.0).frame(Mover::GRIP, Mover::GRIP).content_shape(Shape::RECT)
        .on_drag(DragSpec::after(1.0).global(), move |drag| moving.follows(&drag, |mover, look, scene| mover.pulls(drag.start, drag.at, look, scene)))
        .offset(x * 21.0, y * 21.0).fill_all(corner)
}

/// A side, between its corners.
fn side(moving: &Moving, is_right: bool) -> El {
    let moving = moving.clone();
    Shape::Capsule.fill(Tone::WHITE).frame(6.0, 20.0).shadow(Color::BLACK.opacity(0.5), 2.0, 0.0, 0.0)
        .flex(Flexible { min_w: Some(Mover::GRIP), max_w: Some(Mover::GRIP), min_h: Some(22.0), max_h: Some(f64::INFINITY), ..flexible() }).content_shape(Shape::RECT)
        .on_drag(DragSpec::after(1.0).global(), move |drag| moving.follows(&drag, |mover, look, scene| mover.stretches(drag.dx, is_right, look, scene)))
        .pad_y(10.0).offset(if is_right { 22.0 } else { -22.0 }, 0.0).fill_all(if is_right { Align::TRAILING } else { Align::LEADING })
}

impl SubtitleMover {
    fn scene(&self) -> MoverScene {
        let model = &self.state.model;
        let (kind, has_second) = model.subtitles.with(|all| {
            (all.iter().find(|track| track.selected).map_or(SubtitleKind::Plain, |track| track.kind), all.iter().any(|track| track.is_second))
        });
        // Our player puts them anywhere.
        MoverScene { layout: self.layout, shape: model.shape.get(), fills: model.choices.with(|choices| choices.fills), kind, goes_anywhere: true, has_second, is_anime: model.has_anime_subtitles() }
    }

    fn block(&self, moving: &Moving, mover: &Mover, look: &SubtitleLook) -> El {
        let scene = &moving.scene;
        let now = mover.now(look);
        let (spot, wide) = mover.spot(look, scene);
        let line = Line { dash: Some((Rc::from([6.0, 5.0]), 0.0)), ..Line::new(1.5) };
        let around = zstack(els![
            Shape::rounded(6.0).stroke(Tone::WHITE.opacity(0.9), line).padding(0.75),
            handle(moving, Align::TOP_LEADING, -1.0, -1.0), handle(moving, Align::TOP_TRAILING, 1.0, -1.0),
            handle(moving, Align::BOTTOM_LEADING, -1.0, 1.0), handle(moving, Align::BOTTOM_TRAILING, 1.0, 1.0),
            scene.widens().then(|| group(els![side(moving, false), side(moving, true)])),
        ]);
        let tells = moving.mover;
        SubtitleBlock {
            look: now.clone(), screen: self.layout.size, picture: scene.picture(), scale: scene.drawn(now).place(scene.is_upright()).scale, wide, spot, around: Some(around),
            tell: Rc::new(move |fit, middle| tells.update(|mover| mover.tell(fit, middle))),
        }.el().says(Says { label: Some(tr!("Where subtitles stand").into()), value: Some(scene.spoken(now).into()), is_whole: true, ..Says::default() })
    }

    fn controls(&self, theme: &Theme, moving: &Moving, mover: &Mover, look: &SubtitleLook) -> El {
        let (scene, layout, state) = (&moving.scene, self.layout, &self.state);
        let (now, resets, letters, styles) = (mover.now(look).clone(), moving.clone(), state.clone(), moving.clone());
        let place = *now.place(scene.is_upright());
        let heading = vstack(1.0, els![text(scene.heading()).lettering(16.0, Bold), text(scene.about(&now)).lettering(14.0, Regular).fg(theme.muted)]).align(H::Leading).fixed(false, true);
        let buttons = group(els![
            mover.can_reset(look, scene).then(|| quiet(tr!("Reset"), 40.0, 14.0, move || resets.keeps(|mover, look, scene| mover.resets(look, scene))).accessibility_label(tr!("Reset size and place"))),
            (scene.kind != SubtitleKind::Pictures).then(|| quiet(tr!("Letters"), 40.0, 14.0, move || letters.open_panel(PlayerPanel::Letters)).accessibility_label(tr!("Letters and colours"))),
        ]);
        let head = if layout.is_compact() {
            // Beside the buttons the words would stand in five short lines, and the panel over the box it is about.
            group(els![hstack(12.0, els![heading, spacer(0.0), bar_close(state)]).align(V::Top), hstack(12.0, els![buttons])])
        } else {
            hstack(12.0, els![heading, spacer(0.0), buttons, bar_close(state)])
        };
        let tiles = now.shapes(scene.kind).then(|| style_tiles(now.style, 58.0, move |style| {
            let mut look = styles.look();
            look.choose(style);
            styles.state.model.set_subtitle_look(look);
            styles.state.touch();
        }).max_width(360.0));
        let lines = vstack(0.0, els![
            moving.step(tr!("Size"), place.size_words(), Mover::grows),
            moving.step(tr!("Height"), place.height_words(), Mover::rises),
            moving.step(tr!("Left or right"), place.side_words(), Mover::goes_right),
            scene.widens().then(|| moving.step(tr!("Width"), place.wide_words(), Mover::widens)),
        ]);
        let (parts, shape) = (els![tiles, lines], Shape::rounded(theme.panel_corner));
        vstack(8.0, els![head, if layout.is_compact() { vstack(4.0, parts).align(H::Leading) } else { hstack(26.0, parts) }]).align(H::Leading)
            .fg(theme.text).padding(14.0).back(theme.sheet, shape.clone()).overlay(shape.clone().border(theme.line, 1.0)).content_shape(shape)
            // The line doesn't follow the pointer here.
            .on_tap(|| {}).on_drag(DragSpec::after(4.0), |_| {}).max_width(Mover::WIDEST)
    }
}

impl View for SubtitleMover {
    fn body(&self, cx: &mut Cx) -> El {
        let (theme, held) = (cx.theme(), cx.keep(|| std::cell::Cell::new(false)));
        let moving = Moving { state: self.state.clone(), mover: cx.state(Mover::default), scene: self.scene() };
        let (mover, look) = (moving.mover.get(), self.state.model.choices.with(|choices| choices.subtitle_look.clone()));
        let (is_low, is_held, insets) = (mover.is_low(&look, &moving.scene), mover.is_held(), moving.scene.insets());
        let (drags, pinches) = (moving.clone(), moving.clone());
        let (comes, goes, pauses) = (self.state.model.clone(), self.state.model.clone(), held.clone());
        zstack(els![
            color(Tone::BLACK.opacity(0.3)).content_shape(Shape::RECT).on_tap(|| {}).accessibility_hidden(true),
            self.block(&moving, &mover, &look),
            vstack(0.0, els![(!is_low).then(|| spacer(0.0)), self.controls(&theme, &moving, &mover, &look), is_low.then(|| spacer(0.0))]).insets(insets)
                // The whole screen is for the line while a hand has it.
                .animation_of(Animation::ease_out(0.16), move |el| el.opacity(if is_held { 0.0 } else { 1.0 })),
        ]).content_shape(Shape::RECT)
            .on_drag(DragSpec::after(4.0), move |drag| drags.follows(&drag, |mover, look, scene| mover.drags(point(drag.dx, drag.dy), look, scene)))
            .on_pinch(move |times| pinches.keeps(|mover, look, scene| { mover.pinches(times, look, scene); mover.ends(look, scene) }))
            .text_up_to(TextSize::XXX_LARGE)
            .on_appear(move || { comes.move_subtitles(true); if !comes.paused.peek() { comes.hold(); pauses.set(true) } })
            .on_disappear(move || { goes.move_subtitles(false); if held.get() { goes.resume() } })
    }
}
