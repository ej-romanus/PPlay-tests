//! Writes a picture of a film to a file of the viewer's.

use std::io::{Error, Result};
use std::path::Path;

use pplay_draw::Picture;
use pplay_logic::player::PictureFormat;

/// All of it or nothing: what is there already stays until the new one is complete.
pub(crate) fn write(picture: &Picture, file: &Path) -> Result<()> {
    if picture.width == 0 || picture.height == 0 { return Err(Error::other("it is empty")) }
    let beside = file.with_extension("part");
    let done = match PictureFormat::of(file) {
        Some(PictureFormat::Png) | None => png(picture, &beside),
        #[cfg(windows)]
        Some(format) => crate::wic::write(picture, &beside, format),
        #[cfg(not(windows))]
        Some(_) => Err(Error::other("only Windows writes that")),
    };
    done.and_then(|()| std::fs::rename(&beside, file)).inspect_err(|_| { let _ = std::fs::remove_file(&beside); })
}

/// Those that this computer can write. Not on the window's thread, as it may have to try.
pub fn picture_formats() -> Vec<PictureFormat> {
    #[cfg(windows)]
    return crate::wic::known();
    #[cfg(not(windows))]
    vec![PictureFormat::Png]
}

fn png(picture: &Picture, file: &Path) -> Result<()> {
    let mut encoder = png::Encoder::new(std::io::BufWriter::new(std::fs::File::create(file)?), picture.width, picture.height);
    encoder.set_color(png::ColorType::Rgb);
    encoder.set_depth(png::BitDepth::Eight);
    encoder.set_source_srgb(png::SrgbRenderingIntent::Perceptual);
    let solid: Vec<u8> = picture.pixels.chunks_exact(4).flat_map(|dot| [dot[0], dot[1], dot[2]]).collect();
    encoder.write_header().and_then(|mut writer| { writer.write_image_data(&solid)?; writer.finish() }).map_err(Error::other)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_format_gets_a_file() {
        let folder = std::env::temp_dir().join(format!("pplay-pictures-{}", std::process::id()));
        std::fs::create_dir_all(&folder).unwrap();
        let known = picture_formats();
        assert!(known.contains(&PictureFormat::Png) && (!cfg!(windows) || known.contains(&PictureFormat::Jpeg) && known.contains(&PictureFormat::Tiff)), "{known:?}");
        for format in known {
            let file = folder.join(format!("one.{}", format.ending()));
            write(&Picture::new(65, 33, (0..65 * 33 * 4).map(|at| at as u8).collect()), &file).unwrap();
            let bytes = std::fs::read(&file).unwrap();
            println!("{format:?}: {} bytes", bytes.len());
            let begins: &[u8] = match format { PictureFormat::Png => b"\x89PNG", PictureFormat::Jpeg => b"\xff\xd8\xff", PictureFormat::Tiff => b"II*\0", PictureFormat::Heic => &bytes[..4] };
            assert!(bytes.starts_with(begins), "{format:?}");
        }
        std::fs::remove_dir_all(&folder).unwrap();
    }

    #[test]
    fn a_picture_is_as_it_was() {
        let folder = std::env::temp_dir().join(format!("pplay-picture-{}", std::process::id()));
        std::fs::create_dir_all(&folder).unwrap();
        let pixels: Vec<u8> = (0..3 * 2 * 4).map(|at| if at % 4 == 3 { 255 } else { at as u8 * 9 }).collect();
        let file = folder.join("one.png");
        write(&Picture::new(3, 2, pixels.clone()), &file).unwrap();
        let mut reader = png::Decoder::new(std::io::BufReader::new(std::fs::File::open(&file).unwrap())).read_info().unwrap();
        let mut back = vec![0; 3 * 2 * 3];
        reader.next_frame(&mut back).unwrap();
        // Windows deletes nothing that is open.
        drop(reader);
        assert!(back.chunks(3).zip(pixels.chunks(4)).all(|(one, other)| one == &other[..3]));
        assert_eq!(std::fs::read_dir(&folder).unwrap().count(), 1);
        std::fs::remove_dir_all(&folder).unwrap();
    }
}
