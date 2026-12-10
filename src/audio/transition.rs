//! Choose an overlap that fits the outgoing track's measured ending.
use std::time::Duration;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Crossfade {
    Off,
    Fixed(u32),
    Playlist,
}

impl Crossfade {
    const AUTOMATIC: u32 = u32::MAX;

    pub(super) fn encode(self) -> u32 {
        match self {
            Self::Off => 0,
            Self::Fixed(seconds) => (seconds.saturating_mul(1000)).min(Self::AUTOMATIC - 1),
            Self::Playlist => Self::AUTOMATIC,
        }
    }

    pub(super) fn overlap_ms(value: u32, natural_fade: Option<Duration>, speed: f32) -> u32 {
        if value == Self::AUTOMATIC {
            // A hard ending gets a short blend. Give a track with a natural outro
            // more room, and use a medium fade until tail analysis is available.
            crate::mix::automatic_overlap(natural_fade.map(|fade| fade.as_secs_f32() * 1000.0 / speed))
        } else {
            value
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn playlist_overlap_adapts_to_the_ending_and_playback_speed() {
        let auto = Crossfade::Playlist.encode();
        assert_eq!(Crossfade::overlap_ms(auto, None, 1.0), 5000);
        assert_eq!(Crossfade::overlap_ms(auto, Some(Duration::ZERO), 1.0), 2400);
        assert_eq!(Crossfade::overlap_ms(auto, Some(Duration::from_secs(4)), 1.0), 5200);
        assert_eq!(Crossfade::overlap_ms(auto, Some(Duration::from_secs(4)), 2.0), 3200);
        assert_eq!(Crossfade::overlap_ms(auto, Some(Duration::from_secs(20)), 1.0), 8000);
    }

    #[test]
    fn fixed_and_disabled_overlap_ignore_the_ending() {
        let fade = Some(Duration::from_secs(2));
        assert_eq!(Crossfade::overlap_ms(Crossfade::Off.encode(), fade, 2.0), 0);
        assert_eq!(Crossfade::overlap_ms(Crossfade::Fixed(7).encode(), fade, 2.0), 7000);
    }
}
