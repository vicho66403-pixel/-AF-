//! Select listening seeds and merge their recommendations into a single queue.

use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::time::Duration;

use crate::model::{Thumb, Track};

#[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Deserialize, serde::Serialize)]
pub struct Day {
    year: i16,
    ordinal: i16,
}

impl Day {
    pub fn of(now: &jiff::Zoned) -> Self {
        Self { year: now.year(), ordinal: now.day_of_year() }
    }

    pub fn today() -> Self {
        Self::of(&jiff::Zoned::now())
    }

    pub fn label(self) -> String {
        format!("{}°", self.ordinal)
    }

    pub fn refresh_after(now: &jiff::Zoned) -> Duration {
        let until_midnight = now.tomorrow().and_then(|day| day.start_of_day()).ok()
            .map(|midnight| now.duration_until(&midnight).as_secs_f64())
            .unwrap_or(60.0);
        Duration::from_secs_f64(until_midnight.clamp(0.01, 60.0))
    }
}

#[derive(Clone, serde::Deserialize, serde::Serialize)]
pub struct SavedEdition {
    pub day: Day,
    pub playlist_id: String,
    pub cover_uploaded: bool,
}

#[derive(serde::Deserialize, serde::Serialize)]
struct DailyTracks {
    day: Day,
    tracks: Vec<Track>,
}

pub struct Store(PathBuf);

impl Store {
    pub fn new(data_dir: &Path, account: Option<&(String, String)>) -> Self {
        Self::scoped(data_dir, "made-for-you", account)
    }

    pub(crate) fn scoped(data_dir: &Path, feature: &str, account: Option<&(String, String)>) -> Self {
        use sha2::{Digest, Sha256};
        let scope = match account {
            Some((id, channel)) => {
                let mut hash = Sha256::new();
                hash.update((id.len() as u64).to_le_bytes());
                hash.update(id);
                hash.update(channel);
                format!("{:x}", hash.finalize())
            }
            None => "local".to_owned(),
        };
        Self(data_dir.join(feature).join(scope))
    }

    pub fn load_tracks(&self, day: Day) -> Option<Vec<Track>> {
        let cached: DailyTracks = self.read("current.json")?;
        (cached.day == day && !cached.tracks.is_empty()).then_some(cached.tracks)
    }

    pub fn remember_tracks(&self, day: Day, tracks: &[Track]) -> anyhow::Result<()> {
        self.write("current.json", &DailyTracks { day, tracks: tracks.to_vec() })
    }

    fn edition_file(day: Day) -> String {
        format!("saved-{}-{}.json", day.year, day.ordinal)
    }

    pub fn load_saved(&self, day: Day) -> Option<SavedEdition> {
        self.read(&Self::edition_file(day))
    }

    pub fn remember_saved(&self, edition: &SavedEdition) -> anyhow::Result<()> {
        self.write(&Self::edition_file(edition.day), edition)
    }

    pub fn forget_saved(&self, day: Day) {
        let _ = std::fs::remove_file(self.0.join(Self::edition_file(day)));
    }

    pub fn saved_editions(&self) -> Vec<SavedEdition> {
        std::fs::read_dir(&self.0).into_iter().flatten().flatten()
            .filter_map(|entry| {
                let name = entry.file_name();
                let name = name.to_str()?;
                if !name.starts_with("saved-") || !name.ends_with(".json") {
                    return None;
                }
                self.read(name)
            }).collect()
    }

    pub(crate) fn read<T: serde::de::DeserializeOwned>(&self, name: &str) -> Option<T> {
        serde_json::from_slice(&std::fs::read(self.0.join(name)).ok()?).ok()
    }

    pub(crate) fn write<T: serde::Serialize>(&self, name: &str, value: &T) -> anyhow::Result<()> {
        std::fs::create_dir_all(&self.0)?;
        let file = self.0.join(name);
        let temp = file.with_extension(format!("{}.tmp", std::process::id()));
        std::fs::write(&temp, serde_json::to_vec(value)?)?;
        std::fs::rename(temp, file)?;
        Ok(())
    }
}

const COVER_SIZE: u16 = 640;

pub fn cover(day: Day) -> anyhow::Result<Vec<u8>> {
    use skrifa::{FontRef, MetadataProvider, instance::{LocationRef, Size}};
    use vello_cpu::{Glyph, Pixmap, RenderContext, Resources, color::AlphaColor, kurbo::Rect, peniko::{Blob, FontData}};

    let bytes = crate::theme::af::BARLOW;
    let font = FontRef::new(bytes)?;
    let font_data = FontData::new(Blob::new(std::sync::Arc::new(bytes)), 0);
    let side = f64::from(COVER_SIZE);
    let mut render = RenderContext::new(COVER_SIZE, COVER_SIZE);
    let mut resources = Resources::new();
    render.set_paint(AlphaColor::from_rgb8(255, 212, 0));
    render.fill_rect(&Rect::new(0.0, 0.0, side, side));
    render.set_paint(AlphaColor::from_rgb8(17, 17, 17));

    // Center the ink of each line, including the raised ordinal symbol.
    for (line, px, cy) in [(day.label(), 240.0, 310.0), ("4U".to_owned(), 56.0, 527.0)] {
        let size = Size::new(px);
        let location = LocationRef::default();
        let metrics = font.glyph_metrics(size, location);
        let mut x = 0.0_f32;
        let mut glyphs = Vec::new();
        let mut bounds = (f32::INFINITY, f32::INFINITY, f32::NEG_INFINITY, f32::NEG_INFINITY);
        for ch in line.chars() {
            let Some(id) = font.charmap().map(ch) else { continue };
            if let Some(r) = metrics.bounds(id) {
                bounds.0 = bounds.0.min(x + r.x_min);
                bounds.1 = bounds.1.min(r.y_min);
                bounds.2 = bounds.2.max(x + r.x_max);
                bounds.3 = bounds.3.max(r.y_max);
            }
            glyphs.push(Glyph { id: id.to_u32(), x, y: 0.0 });
            x += metrics.advance_width(id).unwrap_or_default();
        }
        let dx = side as f32 * 0.5 - (bounds.0 + bounds.2) * 0.5;
        let dy = cy + (bounds.1 + bounds.3) * 0.5;
        render.glyph_run(&mut resources, &font_data).font_size(px).hint(false).fill_glyphs(glyphs.into_iter().map(|g| Glyph {
            x: g.x + dx, y: dy, ..g
        }));
    }
    let mut surface = Pixmap::new(COVER_SIZE, COVER_SIZE);
    render.render(&mut surface, &mut resources);
    let rgb: Vec<u8> = surface.data_as_u8_slice().chunks_exact(4).flat_map(|pixel| [pixel[0], pixel[1], pixel[2]]).collect();
    let mut jpeg = Vec::new();
    let size = u32::from(COVER_SIZE);
    image::codecs::jpeg::JpegEncoder::new_with_quality(&mut jpeg, 92).encode(&rgb, size, size, image::ExtendedColorType::Rgb8)?;
    Ok(jpeg)
}

pub fn cover_thumb(ctx: &egui::Context, day: Day) -> anyhow::Result<Thumb> {
    let url = format!("bytes://4u/{}.jpg", day.ordinal);
    if ctx.try_load_bytes(&url).is_err() {
        ctx.include_bytes(url.clone(), cover(day)?);
    }
    Ok(Thumb { url, width: u32::from(COVER_SIZE), height: u32::from(COVER_SIZE) })
}

const SEED_LIMIT: usize = 4;
const TRACK_LIMIT: usize = 30;
pub const RADIO_LIMIT: usize = 16;

fn usable(track: &Track, clean: bool) -> bool {
    !track.id.is_empty() && !track.title.trim().is_empty() && (!clean || !track.explicit)
}

/// Use recent tracks first, allowing each artist's radio to contribute once.
pub fn seeds<'a>(tracks: impl IntoIterator<Item = &'a Track>, clean: bool) -> Vec<Track> {
    let mut ids = HashSet::new();
    let mut artists = HashSet::new();
    tracks.into_iter().filter(|track| {
        if !usable(track, clean) || !ids.insert(&track.id) {
            return false;
        }
        track.artists.first().is_none_or(|artist| {
            let name = artist.name.trim().to_lowercase();
            name.is_empty() || artists.insert(name)
        })
    }).take(SEED_LIMIT).cloned().collect()
}

/// Alternate between seeds and their related songs so any one radio can't take over.
pub fn tracks(radios: Vec<(Track, Vec<Track>)>, clean: bool) -> Vec<Track> {
    let mut seen = HashSet::new();
    let mut groups: Vec<_> = radios.into_iter().map(|(seed, tracks)| std::iter::once(seed).chain(tracks)).collect();
    let mut mix = Vec::new();
    while mix.len() < TRACK_LIMIT {
        let before = mix.len();
        for group in &mut groups {
            if let Some(track) = group.find(|track| usable(track, clean) && seen.insert(track.id.clone())) {
                mix.push(track);
                if mix.len() == TRACK_LIMIT {
                    break;
                }
            }
        }
        if mix.len() == before {
            break;
        }
    }
    mix
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::Link;

    fn song(id: &str, artist: &str, explicit: bool) -> Track {
        Track {
            id: id.into(), title: id.into(), explicit,
            artists: vec![Link { id: None, name: artist.into() }],
            ..Track::default()
        }
    }

    #[test]
    fn rolls_over_at_local_midnight_and_counts_leap_years() {
        let before: jiff::Zoned = "2026-09-25T23:59:59-03:00[America/Santiago]".parse().unwrap();
        assert_eq!(Day::of(&before).label(), "268°");
        assert_eq!(Day::refresh_after(&before), Duration::from_secs(1));
        let tomorrow = before.tomorrow().unwrap().start_of_day().unwrap();
        assert_eq!(Day::of(&tomorrow).label(), "269°");
        let last: jiff::Zoned = "2024-12-31T23:59:59Z[UTC]".parse().unwrap();
        assert_eq!(Day::of(&last).label(), "366°");
        assert_eq!(Day::of(&last.tomorrow().unwrap()).label(), "1°");
    }

    #[test]
    fn numbered_cover_is_a_square_jpeg() {
        let day = Day { year: 2026, ordinal: 268 };
        let picture = image::load_from_memory(&cover(day).unwrap()).unwrap().to_rgb8();
        assert_eq!(picture.dimensions(), (u32::from(COVER_SIZE), u32::from(COVER_SIZE)));
        let [r, g, b] = picture.get_pixel(10, 10).0;
        assert!(r > 240 && g > 200 && b < 20);
        let ink = picture.enumerate_pixels().filter(|(_, y, p)| (200..410).contains(y) && p[0] < 45).count();
        assert!(ink > 5_000);
    }

    #[test]
    fn different_artists_seed_the_mix() {
        let tracks = [song("a", "One", false), song("b", "one", false), song("c", "Two", true), song("d", "Three", false)];
        assert_eq!(seeds(&tracks, true), vec![tracks[0].clone(), tracks[3].clone()]);
        assert!(seeds(&[], false).is_empty());
    }

    #[test]
    fn alternates_unique_songs_and_keeps_seeds_if_radio_fails() {
        let first = song("a", "One", false);
        let second = song("b", "Two", false);
        let third = song("c", "Three", false);
        let related = song("d", "Four", false);
        let radios = vec![
            (first.clone(), vec![second.clone(), song("x", "Five", true), related.clone()]),
            (second.clone(), vec![]),
            (third.clone(), vec![related.clone()]),
        ];
        assert_eq!(tracks(radios, true), vec![first, second, third, related]);
    }
}
