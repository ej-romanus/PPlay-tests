//! What the engine is started with.

use std::path::Path;

use pplay_base::net;
use serde::Serialize;

use crate::TorrentServer;

#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TorrentConfig {
    pub cache_dir: String,
    pub token: String,
    pub port: u16,
    pub cache_bytes: i64,
    pub readahead_bytes: i64,
    #[serde(rename = "uploadBytesPerS")]
    pub upload_bytes_per_s: i64,
    pub metadata_seconds: u64,
}

impl TorrentConfig {
    /// Makes the folder and looks how much room there is, so not for the window's thread.
    pub fn new(folder: &Path, token: &str, port: u16, saves_data: bool) -> std::io::Result<TorrentConfig> {
        std::fs::create_dir_all(folder)?;
        Ok(TorrentConfig {
            cache_dir: folder.join("Torrents").to_string_lossy().into_owned(),
            token: token.to_owned(),
            port,
            cache_bytes: Self::cache_bytes(crate::library::free_space(folder).unwrap_or(0)),
            readahead_bytes: Self::readahead(saves_data),
            upload_bytes_per_s: Self::upload(saves_data),
            metadata_seconds: TorrentServer::PATIENCE.as_secs(),
        })
    }

    /// Below 0 nobody gets anything from this PC.
    pub fn upload(saves_data: bool) -> i64 { if saves_data { -1 } else { 256 << 10 } }

    /// How much is fetched ahead, to the disk: enough for people who come and go, and for a pause to help on a slow line.
    pub fn readahead(saves_data: bool) -> i64 { if saves_data { 64 << 20 } else { 256 << 20 } }

    /// Up to 2 GB, and never more than a quarter of what is free. To the engine 0 would mean its own choice.
    pub fn cache_bytes(free: i64) -> i64 { (free / 4).min(2 << 30).max(64 << 20) }

    /// On mobile data, on someone's hotspot, and where the viewer wants to save data. Notes the reader, who is told when it changes.
    pub fn saves_data() -> bool { let line = net::connection(); line.is_expensive || line.is_constrained }

    pub fn text(&self) -> String { serde_json::to_string(self).unwrap_or_default() }
}
