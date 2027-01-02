use crate::{Icon, icon, stretched};

#[test]
fn every_icon_is_drawn_in_the_colour_of_its_text() {
    for icon in Icon::ALL {
        let picture = icon.picture(24.0, 2.0);
        assert!(picture.is_shape && picture.width.max(picture.height) == 48, "{icon:?}: {picture:?}");
        assert!(picture.pixels.iter().skip(3).step_by(4).any(|there| *there > 200), "{icon:?} is empty");
    }
}

#[test]
fn a_mark_keeps_its_shape_and_some_their_colours() {
    let dolby = icon("mark-dolby", 24.0, 24.0, 2.0).unwrap();
    assert!(dolby.is_shape);
    assert_eq!((dolby.width, dolby.height), (48, 34));
    let tomato = icon("mark-tomato-fresh", 20.0, 20.0, 1.0).unwrap();
    assert!(!tomato.is_shape);
    assert_eq!(tomato.pixels[(14 * 20 + 6) * 4..][..4], [0xfa, 0x32, 0x0a, 255]);
    let shade = icon("icon-play-shade", 76.0, 76.0, 2.0).unwrap();
    assert!(!shade.is_shape && shade.width == 152);
    let front = stretched("icon-markfront", 118.0, 100.0, 1.0).unwrap();
    assert!(front.is_shape && (front.width, front.height) == (118, 100));
    assert!(icon("icon-nothing", 24.0, 24.0, 1.0).is_none() && icon("icon-play", 0.0, 24.0, 1.0).is_none());
}

#[test]
fn an_icon_is_drawn_once() {
    assert_eq!(Icon::Play.picture(31.0, 1.5), Icon::Play.picture(31.0, 1.5));
    assert_ne!(Icon::Play.picture(31.0, 1.5), Icon::Play.picture(31.0, 2.0));
}
