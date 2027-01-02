use crate::player::LinkParser;

/// One file of a torrent.
#[derive(Clone, Debug, PartialEq)]
pub struct TorrentFile {
    pub index: i64,
    pub name: String,
    pub path: String,
    pub length: i64,
}

impl TorrentFile {
    pub const VIDEOS: [&'static str; 13] = ["mkv", "mp4", "m4v", "mov", "webm", "avi", "ts", "m2ts", "wmv", "mpg", "mpeg", "flv", "ogv"];

    pub fn title(&self) -> String {
        LinkParser::title_of_file(&self.name)
    }
    pub fn is_video(&self) -> bool {
        self.name.rsplit_once('.').is_some_and(|(_, ending)| TorrentFile::VIDEOS.iter().any(|one| ending.eq_ignore_ascii_case(one)))
    }
}
