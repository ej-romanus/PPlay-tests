//! A line in the viewer's style that stands on a screen where the film's own will. Its words glide to their new places when it breaks.

use pplay_draw::geom::Point;
use pplay_logic::player::look::{SubtitleBlock as Block, SubtitleLook, SubtitleSample as Sample, SubtitleSpot, SubtitleSpread, SubtitleWords, colour};

use crate::player::subtitle_sample_in;
use crate::prelude::*;

pub struct SubtitleBlock {
    pub look: SubtitleLook,
    /// All of the screen that they can be on.
    pub screen: Size,
    pub picture: f64,
    pub scale: f64,
    /// How wide they may be, as a part of the screen's width.
    pub wide: Option<f64>,
    pub spot: SubtitleSpot,
    /// What is drawn around them. It has a little room on all sides, but never leaves the screen.
    pub around: Option<El>,
    pub tell: Rc<dyn Fn(SubtitleSpread, Point)>,
}

impl View for SubtitleBlock {
    fn body(&self, cx: &mut Cx) -> El {
        let sample = cx.keep(SubtitleWords::sample);
        let sizes = cx.state(|| vec![Size::ZERO; sample.all.len()]);
        let (letters, known) = (Sample::letters(self.picture, self.scale), sizes.get());
        let is_known = known.iter().all(|size| size.w > 0.0);
        let block = Block::of(&known, &sample, letters, self.wide, self.spot, self.screen);
        let (fit, middle, frame) = (&block.fit, block.middle, block.frame);
        let small = fit.small;
        let words = sample.all.iter().enumerate().map(|(place, word)| {
            subtitle_sample_in(word.clone(), &self.look, self.picture, self.scale, false).fixed_size()
                .on_geometry_change(|geo| geo.size, move |size| sizes.update(|all| all[place] = *size))
                .scale(small).offset(block.offsets[place].x, block.offsets[place].y).accessibility_hidden(true).id(place)
        }).collect::<Vec<El>>();
        let shared = self.look.letters().box_opacity.filter(|_| is_known)
            .map(|opacity| color(colour(&self.look.letters().edge_colour).opacity(opacity)).frame(block.shared.w, block.shared.h));
        let (all, tell, glides) = (self.screen, self.tell.clone(), (!cx.reduces_motion()).then(|| Animation::spring(Block::GLIDES.0, Block::GLIDES.1)));
        zstack(els![
            // Only what is inside glides. All of it stays under the finger.
            zstack(els![shared, words]).animation(glides, fit.lines.clone()),
            // It keeps to the finger, and all of its parts stay together.
            self.around.clone().map(|around| around.frame(frame.w, frame.h).offset(frame.x + frame.w / 2.0 - middle.x, frame.y + frame.h / 2.0 - middle.y).still()),
        ]).opacity(if is_known { 1.0 } else { 0.0 }).frame(all.w, all.h).offset(middle.x - all.w / 2.0, middle.y - all.h / 2.0)
            .on_change_initial((block.fit.clone(), middle, is_known), move |_, (fit, middle, is_known)| if *is_known { tell(fit.clone(), *middle) })
    }
}
