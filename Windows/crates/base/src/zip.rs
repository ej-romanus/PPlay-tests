//! Takes files out of a ZIP archive that is in memory. Nothing is written anywhere.

use std::collections::BTreeMap;

use flate2::{Decompress, FlushDecompress};

/// Far more than a table of someone's films has.
const LARGEST: usize = 40 << 20;

/// - `is_wanted`: by the file's path inside.
///
/// `None` for what isn't an archive. A file that can't be read is left out.
pub fn files(archive: &[u8], is_wanted: impl Fn(&str) -> bool) -> Option<BTreeMap<String, Vec<u8>>> {
    let bytes = Archive(archive);
    // The list of files is at the end, and only a comment can come after what says where.
    let last = archive.len().checked_sub(22)?;
    let end = (last.saturating_sub(65_535)..=last).rev().find(|place| bytes.long(*place) == Some(0x0605_4B50))?;
    let (count, mut place) = (bytes.short(end + 10)?, bytes.long(end + 16)?);
    let mut files = BTreeMap::new();
    for _ in 0..count {
        let Some(entry) = bytes.entry(place) else { break };
        place = entry.next;
        if entry.path.ends_with('/') || !is_wanted(&entry.path) || entry.size > LARGEST { continue }
        let content = (|| {
            if bytes.long(entry.start)? != 0x0403_4B50 { return None }
            let (own_name, own_extra) = (bytes.short(entry.start + 26)?, bytes.short(entry.start + 28)?);
            bytes.part(entry.start + 30 + own_name + own_extra, entry.packed)
        })();
        let Some(content) = content else { continue };
        let data = match entry.way { 0 => Some(content.to_vec()), 8 => unpacked(content, entry.size), _ => None };
        if let Some(data) = data { files.insert(entry.path, data); }
    }
    Some(files)
}

/// Never more than the archive says that there is.
fn unpacked(content: &[u8], size: usize) -> Option<Vec<u8>> {
    if size == 0 || content.is_empty() { return (size == 0).then(Vec::new) }
    let mut data = Vec::with_capacity(size);
    Decompress::new(false).decompress_vec(content, &mut data, FlushDecompress::Finish).ok()?;
    data.truncate(size);
    (data.len() == size).then_some(data)
}

struct Entry { way: usize, packed: usize, size: usize, start: usize, path: String, next: usize }

struct Archive<'a>(&'a [u8]);

impl<'a> Archive<'a> {
    fn part(&self, start: usize, count: usize) -> Option<&'a [u8]> { self.0.get(start..start.checked_add(count)?) }
    fn short(&self, place: usize) -> Option<usize> { self.part(place, 2).map(|part| u16::from_le_bytes([part[0], part[1]]) as usize) }
    fn long(&self, place: usize) -> Option<usize> { self.part(place, 4).map(|part| u32::from_le_bytes([part[0], part[1], part[2], part[3]]) as usize) }

    fn entry(&self, place: usize) -> Option<Entry> {
        if self.long(place)? != 0x0201_4B50 { return None }
        let (name, extra, comment) = (self.short(place + 28)?, self.short(place + 30)?, self.short(place + 32)?);
        Some(Entry { way: self.short(place + 10)?, packed: self.long(place + 20)?, size: self.long(place + 24)?, start: self.long(place + 42)?,
                     path: String::from_utf8_lossy(self.part(place + 46, name)?).into_owned(), next: place + 46 + name + extra + comment })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;

    fn archive(files: &[(&str, &[u8], bool)], comment: &[u8]) -> Vec<u8> {
        let (mut all, mut list) = (vec![], vec![]);
        for (name, data, is_packed) in files {
            let content = if *is_packed {
                let mut writer = flate2::write::DeflateEncoder::new(vec![], flate2::Compression::default());
                writer.write_all(data).unwrap();
                writer.finish().unwrap()
            } else { data.to_vec() };
            let way = if *is_packed { 8u16 } else { 0 };
            let sizes = [0, content.len() as u32, data.len() as u32].map(u32::to_le_bytes).concat();
            let start = (all.len() as u32).to_le_bytes();
            all.extend(
                [
                    &0x0403_4B50u32.to_le_bytes()[..],
                    &[20, 0, 0, 0],
                    &way.to_le_bytes(),
                    &[0; 4],
                    &sizes,
                    &(name.len() as u16).to_le_bytes(),
                    &[2, 0],
                    name.as_bytes(),
                    &[9, 9],
                    &content,
                ]
                .concat(),
            );
            list.extend(
                [
                    &0x0201_4B50u32.to_le_bytes()[..],
                    &[20, 0, 20, 0, 0, 0],
                    &way.to_le_bytes(),
                    &[0; 4],
                    &sizes,
                    &(name.len() as u16).to_le_bytes(),
                    &[0; 12],
                    &start,
                    name.as_bytes(),
                ]
                .concat(),
            );
        }
        let (count, place) = ((files.len() as u16).to_le_bytes(), (all.len() as u32).to_le_bytes());
        let end = [
            &0x0605_4B50u32.to_le_bytes()[..],
            &[0; 4],
            &count,
            &count,
            &(list.len() as u32).to_le_bytes(),
            &place,
            &(comment.len() as u16).to_le_bytes(),
            comment,
        ]
        .concat();
        [all, list, end].concat()
    }

    #[test]
    fn files_come_out_as_they_went_in() {
        let long = "Name,Year\n".repeat(5000);
        let made = archive(
            &[
                ("ratings.csv", long.as_bytes(), true),
                ("likes/", b"", false),
                ("likes/films.csv", b"Dune", false),
                ("empty.csv", b"", true),
                ("no.txt", b"no", false),
            ],
            b"a comment",
        );
        let found = files(&made, |path| path.ends_with(".csv") || path.ends_with('/')).unwrap();
        assert_eq!(found.keys().collect::<Vec<_>>(), ["empty.csv", "likes/films.csv", "ratings.csv"]);
        assert_eq!(found["ratings.csv"], long.as_bytes());
        assert_eq!(found["likes/films.csv"], b"Dune");
    }

    #[test]
    fn what_is_no_archive_or_damaged_does_no_harm() {
        assert_eq!(files(b"", |_| true), None);
        assert_eq!(files(&[7; 500], |_| true), None);
        let made = archive(&[("a.csv", &[b'a'; 3000], true), ("b.csv", b"b", false)], b"");
        for at in 0..made.len() {
            for change in [0xff, 0x01, 0x80] {
                let mut damaged = made.clone();
                damaged[at] ^= change;
                let _ = files(&damaged, |_| true);
            }
            let _ = files(&made[..at], |_| true);
        }
        // It says that it is smaller than it is, and then larger.
        let size = made.windows(4).rposition(|part| part == 3000u32.to_le_bytes()).unwrap();
        for (said, is_there) in [(2000u32, true), (4000, false)] {
            let mut changed = made.clone();
            changed[size..size + 4].copy_from_slice(&said.to_le_bytes());
            assert_eq!(files(&changed, |_| true).unwrap().get("a.csv").map(Vec::len), is_there.then_some(said as usize));
        }
    }
}
