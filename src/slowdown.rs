//! An album of the day, drawn from the listener's library and favorite artists.

use std::cmp::Reverse;
use std::collections::HashMap;

use serde::{Deserialize, Serialize};

use crate::made_for_you::Day;
use crate::model::{Card, Target, Thumb, Track};

#[derive(Clone, Serialize, Deserialize)]
pub struct Album {
    pub id: String,
    pub title: String,
    pub artist: String,
    pub thumbs: Vec<Thumb>,
    pub tracks: Vec<Track>,
}

impl Album {
    pub fn eligible(&self, clean: bool) -> bool {
        !self.id.is_empty() && !self.title.trim().is_empty() && self.tracks.len() >= 4
            && self.tracks.iter().all(|t| !t.id.is_empty() && (!clean || !t.explicit))
    }
}

#[derive(Default, Deserialize, Serialize)]
pub struct Editions {
    current: Option<(Day, Album)>,
    /// Newest first. Keep a whole day's choice stable and rotate away from recent picks.
    pub recent: Vec<String>,
}

impl Editions {
    pub fn album(&self, day: Day, clean: bool) -> Option<&Album> {
        let (picked, album) = self.current.as_ref()?;
        (*picked == day && album.eligible(clean)).then_some(album)
    }

    pub fn remember(&mut self, day: Day, album: Album) {
        self.recent.retain(|id| id != &album.id);
        self.recent.insert(0, album.id.clone());
        self.recent.truncate(21);
        self.current = Some((day, album));
    }
}

#[derive(Default)]
pub struct Taste {
    albums: HashMap<String, u32>,
    artists: HashMap<String, u32>,
}

impl Taste {
    pub fn tracks<'a>(&mut self, tracks: impl IntoIterator<Item = &'a Track>, weight: u32, clean: bool) {
        let mut seen = std::collections::HashSet::new();
        for (i, track) in tracks.into_iter().filter(|t| !t.id.is_empty() && (!clean || !t.explicit)
            && seen.insert(t.id.as_str())).take(40).enumerate()
        {
            let score = weight + u32::from(i < 6);
            if let Some(id) = track.album.as_ref().and_then(|a| a.id.as_deref()) {
                self.album(id, score);
            }
            if let Some(id) = track.first_artist_id() {
                *self.artists.entry(id.to_owned()).or_default() += score;
            }
        }
    }

    pub fn album(&mut self, id: &str, score: u32) {
        if !id.is_empty() {
            *self.albums.entry(id.to_owned()).or_default() += score;
        }
    }

    pub fn cards(&mut self, cards: &[Card], weight: u32) {
        for card in cards.iter().take(30) {
            if let Target::Album(id) = &card.target {
                self.album(id, weight);
            }
        }
    }

    pub fn artists(&self) -> Vec<&str> {
        let mut ranked: Vec<_> = self.artists.keys().map(String::as_str).collect();
        ranked.sort_unstable_by_key(|id| (Reverse(self.artists[*id]), *id));
        ranked
    }

    pub fn ranked(&self, recent: &[String]) -> Vec<&str> {
        let mut ranked: Vec<_> = self.albums.keys().map(String::as_str).collect();
        ranked.sort_unstable_by_key(|id| {
            let shown = recent.iter().position(|past| past == id).map_or(0, |i| recent.len() - i);
            (shown, Reverse(self.albums[*id]), *id)
        });
        ranked
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::Link;

    fn track(album: &str, number: u16) -> Track {
        Track {
            id: format!("{album}-{number}"),
            track_nr: Some(number),
            album: Some(Link { id: Some(album.into()), name: album.into() }),
            ..Track::default()
        }
    }

    #[test]
    fn listening_and_downloads_shape_the_pick_but_recent_picks_rotate() {
        let mut taste = Taste::default();
        taste.album("unrelated", 1);
        taste.tracks(&[track("recent", 1), track("recent", 1)], 5, false);
        taste.tracks(&[track("download", 1), track("download", 2)], 3, false);
        assert_eq!(taste.ranked(&[]), ["download", "recent", "unrelated"]);
        assert_eq!(taste.ranked(&["download".into()]), ["recent", "unrelated", "download"]);
    }

    #[test]
    fn the_same_edition_survives_reopening_until_local_midnight() {
        let evening: jiff::Zoned = "2026-09-25T23:59:59-03:00[America/Santiago]".parse().unwrap();
        let day = Day::of(&evening);
        let tomorrow = Day::of(&evening.tomorrow().unwrap());
        let mut album = Album { id: "x".into(), title: "X".into(), artist: "Artist".into(), thumbs: vec![], tracks: (1..=4).map(|n| track("x", n)).collect() };
        assert!(album.eligible(false));
        album.tracks[1].explicit = true;
        let mut editions = Editions::default();
        editions.remember(day, album);
        let reopened: Editions = serde_json::from_str(&serde_json::to_string(&editions).unwrap()).unwrap();
        assert_eq!(reopened.album(day, false).unwrap().tracks[1].track_nr, Some(2));
        assert!(reopened.album(day, true).is_none());
        assert!(reopened.album(tomorrow, false).is_none());
        assert_eq!(reopened.recent, ["x"]);
    }
}
