use std::collections::{HashMap, HashSet};
use std::path::Path;
use std::time::{Duration, Instant};

use crate::backend::{Backend, Req};
use crate::mix::TrackInfo;
use crate::model::Track;

const SETTINGS: &str = "playlist-track-info.json";

#[derive(Clone, Copy)]
pub(super) enum Row {
    Pending,
    Ready(TrackInfo),
}

#[derive(Default)]
pub(super) struct PlaylistStats {
    shown: HashSet<String>,
    cache: HashMap<String, TrackInfo>,
    pending: Option<String>,
    failed: HashMap<String, Instant>,
}

impl PlaylistStats {
    pub fn load(dir: &Path, cache: Option<String>) -> Self {
        let shown = std::fs::read(dir.join(SETTINGS)).ok()
            .and_then(|json| serde_json::from_slice(&json).ok()).unwrap_or_default();
        let cache = cache.and_then(|json| serde_json::from_str(&json).ok()).unwrap_or_default();
        Self { shown, cache, ..Self::default() }
    }

    pub fn saved_cache(&self) -> Option<String> {
        serde_json::to_string(&self.cache).ok()
    }

    pub fn shown(&self, id: &str) -> bool {
        self.shown.contains(id)
    }

    pub fn toggle(&mut self, id: String, dir: &Path) -> std::io::Result<()> {
        let mut shown = self.shown.clone();
        if !shown.remove(&id) {
            shown.insert(id);
        }
        let file = dir.join(SETTINGS);
        let tmp = file.with_extension("json.tmp");
        std::fs::write(&tmp, serde_json::to_vec(&shown).map_err(std::io::Error::other)?)?;
        std::fs::rename(&tmp, &file)?;
        self.shown = shown;
        Ok(())
    }

    /// Only queue tracks in view and keep a single analysis running across playlists.
    pub fn row(&mut self, track: &Track, backend: &Backend) -> Row {
        if let Some(info) = self.cache.get(&track.id) {
            return Row::Ready(*info);
        }
        if self.failed.get(&track.id).is_some_and(|when| when.elapsed() < Duration::from_secs(60))
            || track.artists.iter().any(|a| a.id.as_deref().is_some_and(crate::ytm::is_podcast_show))
        {
            return Row::Ready(TrackInfo::default());
        }
        if self.pending.is_none() {
            self.pending = Some(track.id.clone());
            backend.request(Req::AnalyzeTrack(track.id.clone()));
        }
        Row::Pending
    }

    pub fn analyzed(&mut self, id: String, info: Option<TrackInfo>) {
        if self.pending.as_deref() == Some(&id) {
            self.pending = None;
        }
        if let Some(info) = info {
            self.failed.remove(&id);
            self.cache.insert(id, info);
        } else {
            self.failed.insert(id, Instant::now());
        }
    }
}
