//! The people of a title beside each other, with their faces.

use crate::prelude::*;
use pplay_logic::people::Faces;
use rustc_hash::FxHashMap;

/// A tap leads to what else they did.
pub struct CastStrip {
    pub people: Rc<[String]>,
    /// Those that are known, by their names.
    pub known: Rc<FxHashMap<String, Person>>,
    pub look: Rc<dyn Fn(&str)>,
}

impl View for CastStrip {
    fn body(&self, cx: &mut Cx) -> El {
        let size = if cx.measures().kind() == MeasuresKind::Phone { 78.0 } else { 96.0 };
        let (known, look) = (self.known.clone(), self.look.clone());
        strip_out(FACE_AIR, None, for_each(self.people.iter().cloned(), |name| name.clone(), move |name| {
            let (person, look, tapped) = (known.get(&name), look.clone(), name.clone());
            let hint = if person.is_none() { tr!("Searches for more with this name") } else { tr!("Shows what else they did") };
            PlainPress::LIFT.button(move || look(&tapped), face(&name, person.and_then(|person| person.picture.clone()), size))
                .says(Says { label: Some(name.as_str().into()), hint: Some(hint.into()), is_whole: true, ..Says::default() })
        }))
    }
}

/// On each side of the picture, for a long name.
pub const FACE_AIR: f64 = 7.0;

/// Someone's picture with their name below it.
#[track_caller]
pub fn face(name: &str, picture: Option<Url>, size: f64) -> El {
    let name: Rc<str> = name.into();
    part(move |cx| {
        let theme = cx.theme();
        vstack(8.0, els![
            face_portrait(&name, picture.clone(), size),
            // The first in a row decides how high all of it is.
            text(name.clone()).lettering(13.0, SemiBold).fg(theme.text).text_align(H::Center).line_room(2),
        ]).width(size + 2.0 * FACE_AIR).text_up_to(TextSize::XX_LARGE)
    })
}

/// Someone's picture in a circle, or their initials.
#[track_caller]
pub fn face_portrait(name: &str, picture: Option<Url>, size: f64) -> El {
    let initials = Faces::initials(name);
    part(move |cx| {
        let (theme, is_missing) = (cx.theme(), cx.state(|| false));
        // Comes in softly over the letters, which stay when it doesn't come. Whoever took it had the face in the upper half.
        let portrayed = picture.clone().filter(|_| !is_missing.get())
            .map(|picture| Artwork { anchor: unit(0.5, 0.18), on_missing: Some(Rc::new(move || is_missing.set(true))), ..Artwork::new(Some(picture), pplay_ui::size(size, size), ArtShape::Poster) }.el());
        zstack(els![
            Shape::Circle.fill(theme.surface),
            text(initials.as_str()).title_lettering_for(size * 0.3, &initials).fg(theme.muted),
            portrayed,
        ]).frame(size, size).clip_shape(Shape::Circle)
    })
}
