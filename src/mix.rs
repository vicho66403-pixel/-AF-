//! Saved transition settings and the gain/filter curves shared by playback and previews.
use serde::{Deserialize, Serialize};

pub const CLIP_MS: u32 = 24_000;
pub const RATE: u32 = 24_000;
pub const CHANNELS: u16 = 2;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum Curve {
    Linear,
    #[default]
    Smooth,
    Late,
}

impl Curve {
    pub fn gain(self, progress: f32) -> f32 {
        match self {
            Self::Linear => progress,
            Self::Smooth => progress * progress * (3.0 - 2.0 * progress),
            Self::Late => progress * progress,
        }
    }

    fn bits(self) -> u32 { self as u32 }
    fn from_bits(bits: u32) -> Self {
        match bits {
            1 => Self::Smooth,
            2 => Self::Late,
            _ => Self::Linear,
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum Effect {
    #[default]
    Flat,
    LowPass,
    HighPass,
}

impl Effect {
    fn bits(self) -> u32 { self as u32 }
    fn from_bits(bits: u32) -> Self {
        match bits {
            1 => Self::LowPass,
            2 => Self::HighPass,
            _ => Self::Flat,
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum Eq {
    #[default]
    Flat,
    Bass,
    Middle,
    Treble,
}

impl Eq {
    fn from_bits(bits: u32) -> Self {
        match bits { 1 => Self::Bass, 2 => Self::Middle, 3 => Self::Treble, _ => Self::Flat }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum Mode {
    #[default]
    Even,
    Silk,
    Quick,
    Late,
    Bass,
    Sweep,
}

impl Mode {
    pub const ALL: [Self; 6] = [Self::Even, Self::Silk, Self::Quick, Self::Late, Self::Bass, Self::Sweep];

    pub fn apply(self, mut plan: Transition) -> Transition {
        let (length, outgoing, incoming, eq, effect) = match self {
            Self::Even => (6000, Curve::Linear, Curve::Linear, Eq::Flat, Effect::Flat),
            Self::Silk => (10_000, Curve::Smooth, Curve::Smooth, Eq::Flat, Effect::Flat),
            Self::Quick => (2500, Curve::Late, Curve::Linear, Eq::Flat, Effect::Flat),
            Self::Late => (7000, Curve::Linear, Curve::Late, Eq::Flat, Effect::Flat),
            Self::Bass => (8000, Curve::Smooth, Curve::Smooth, Eq::Bass, Effect::Flat),
            Self::Sweep => (9000, Curve::Smooth, Curve::Smooth, Eq::Flat, Effect::LowPass),
        };
        // Preserve the gap between the end of the fade and the end of the file.
        plan.before_end_ms = plan.before_end_ms.saturating_sub(plan.length_ms).saturating_add(length);
        plan.mode = self;
        plan.length_ms = length;
        plan.outgoing = outgoing;
        plan.incoming = incoming;
        plan.eq = eq;
        plan.effect = effect;
        plan
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Transition {
    pub mode: Mode,
    pub length_ms: u32,
    /// Distance from the end of the outgoing song to where the blend starts.
    pub before_end_ms: u32,
    pub cue_in_ms: u32,
    pub outgoing: Curve,
    pub incoming: Curve,
    pub effect: Effect,
    pub eq: Eq,
}

impl Default for Transition {
    fn default() -> Self {
        Self { mode: Mode::Even, length_ms: 6000, before_end_ms: 6500, cue_in_ms: 0, outgoing: Curve::Smooth, incoming: Curve::Smooth, effect: Effect::Flat, eq: Eq::Flat }
    }
}

impl Transition {
    pub fn bounded(mut self, outgoing_ms: u32, incoming_ms: u32) -> Self {
        self.length_ms = self.length_ms.clamp(500, 15_000).min(outgoing_ms.max(1)).min(incoming_ms.max(1));
        self.before_end_ms = self.before_end_ms.clamp(self.length_ms, CLIP_MS.min(outgoing_ms.max(1)));
        self.cue_in_ms = self.cue_in_ms.min(CLIP_MS.min(incoming_ms).saturating_sub(self.length_ms));
        self
    }

    pub fn shape(self, incoming: bool) -> Shape {
        let (own, other) = if incoming { (self.incoming, self.outgoing) } else { (self.outgoing, self.incoming) };
        Shape { curve: own, effect: self.effect, eq: self.eq, partner: Some(other) }
    }

    pub fn start_ms(self, outgoing_ms: u64) -> u64 { outgoing_ms.saturating_sub(u64::from(self.before_end_ms)) }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct SavedTransition {
    pub playlist: String,
    pub from: String,
    pub to: String,
    pub transition: Transition,
}

#[derive(Clone, Copy, Default)]
pub struct Shape {
    pub curve: Curve,
    pub effect: Effect,
    pub eq: Eq,
    pub partner: Option<Curve>,
}

impl Shape {
    // An outgoing meter reads one atomic word. The low 16 bits keep its duration,
    // the next nine hold the shape, and the audio engine reserves the top bit.
    pub fn encode(self, ms: u32) -> u32 {
        let companion = self.partner.map_or(0, |curve| curve.bits() + 1);
        ms.min(u16::MAX as u32) | self.curve.bits() << 16 | self.effect.bits() << 18 | (self.eq as u32) << 20 | companion << 22
    }

    pub fn decode(word: u32) -> (Self, u32) {
        let partner = (word >> 22 & 3).checked_sub(1).map(Curve::from_bits);
        (Self { curve: Curve::from_bits(word >> 16 & 3), effect: Effect::from_bits(word >> 18 & 3), eq: Eq::from_bits(word >> 20 & 3), partner }, word & u16::MAX as u32)
    }

    /// Complementary gain with a little headroom where the two signals add.
    pub fn gain(self, amount: f32) -> f32 {
        let amount = amount.clamp(0.0, 1.0);
        let own = self.curve.gain(amount);
        let Some(other) = self.partner else { return own };
        let level = own / (own + other.gain(1.0 - amount)).max(f32::EPSILON);
        level.sqrt() / (1.0 + 0.09 * 4.0 * level * (1.0 - level))
    }

    fn effect_strength(self, amount: f32) -> f32 {
        amount * if self.partner.is_some() { 0.46 } else { 1.0 }
    }
}

#[derive(Default)]
pub struct Filter {
    low: [f32; 2],
    mid: [f32; 2],
    effect: [f32; 2],
}

impl Filter {
    fn low_pass(previous: &mut f32, x: f32, hz: f32, rate: u32) -> f32 {
        let dt = std::f32::consts::TAU * hz;
        *previous += (x - *previous) * dt / (rate as f32 + dt);
        *previous
    }

    pub fn sample(&mut self, x: f32, channel: usize, rate: u32, shape: Shape, incoming: bool, t: f32) -> f32 {
        let strength = shape.effect_strength(if incoming { 1.0 - t } else { t });
        let ch = channel % 2;
        let band = match shape.eq {
            Eq::Flat => 0.0,
            Eq::Bass => Self::low_pass(&mut self.low[ch], x, 180.0, rate),
            Eq::Middle => {
                let bass = Self::low_pass(&mut self.low[ch], x, 280.0, rate);
                Self::low_pass(&mut self.mid[ch], x, 2400.0, rate) - bass
            }
            Eq::Treble => x - Self::low_pass(&mut self.mid[ch], x, 2400.0, rate),
        };
        let signal = x - band * strength * 0.82;
        let filtered = match shape.effect {
            Effect::Flat => return signal,
            Effect::LowPass => Self::low_pass(&mut self.effect[ch], signal, 850.0, rate),
            Effect::HighPass => signal - Self::low_pass(&mut self.effect[ch], signal, 620.0, rate),
        };
        signal + (filtered - signal) * strength
    }
}

pub struct Clip {
    pub samples: Vec<f32>,
    pub offset_ms: u32,
    pub duration_ms: u32,
    pub peaks: Vec<f32>,
    pub bpm: Option<u16>,
    pub silence_ms: u32,
    pub natural_fade_ms: u32,
    pub key: Option<&'static str>,
}

/// Estimates for the opening sample of a recording.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct TrackInfo {
    pub bpm: Option<u16>,
    pub key: Option<u8>,
}

impl TrackInfo {
    pub fn note(self) -> Option<&'static str> {
        const NOTES: [&str; 24] = [
            "C", "C♯", "D", "E♭", "E", "F", "F♯", "G", "A♭", "A", "B♭", "B",
            "Cm", "C♯m", "Dm", "E♭m", "Em", "Fm", "F♯m", "Gm", "A♭m", "Am", "B♭m", "Bm",
        ];
        NOTES.get(usize::from(self.key?)).copied()
    }

    pub fn camelot(self) -> Option<&'static str> {
        const KEYS: [&str; 24] = [
            "8B", "3B", "10B", "5B", "12B", "7B", "2B", "9B", "4B", "11B", "6B", "1B",
            "5A", "12A", "7A", "2A", "9A", "4A", "11A", "6A", "1A", "8A", "3A", "10A",
        ];
        KEYS.get(usize::from(self.key?)).copied()
    }
}

impl Clip {
    fn frames(&self) -> usize { self.samples.len() / CHANNELS as usize }

    fn at(&self, frame: usize, channel: usize) -> f32 {
        self.samples.get(frame * CHANNELS as usize + channel).copied().unwrap_or_default()
    }
}

pub fn automatic_overlap(fade_ms: Option<f32>) -> u32 {
    fade_ms.map_or(5000, |ms| ((ms + 1200.0) as u32).clamp(2400, 8000))
}

pub fn automatic(from: Option<&Clip>, to: Option<&Clip>) -> Transition {
    let length_ms = automatic_overlap(from.map(|clip| clip.natural_fade_ms as f32));
    Transition {
        length_ms,
        before_end_ms: length_ms + from.map_or(0, |c| c.silence_ms),
        cue_in_ms: to.map_or(0, |c| c.silence_ms),
        outgoing: Curve::Linear,
        incoming: Curve::Linear,
        ..Transition::default()
    }
}

fn clip_level(clip: &Clip, start: usize, frames: usize) -> f32 {
    let channels = CHANNELS as usize;
    let (sum, count) = clip.samples.iter().skip(start * channels).take(frames * channels)
        .filter(|sample| sample.abs() >= 0.003)
        .fold((0.0, 0usize), |(sum, count), sample| (sum + sample * sample, count + 1));
    if count < RATE as usize / 4 { 0.0 } else { (sum / count as f32).sqrt() }
}

/// Leave a few seconds on both sides of the overlap for an audition in context.
pub fn preview(from: &Clip, to: &Clip, transition: Transition) -> Vec<f32> {
    let config = transition.bounded(from.duration_ms, to.duration_ms);
    let sample_frame = |ms: u32| ms as usize * RATE as usize / 1000;
    let point = config.start_ms(u64::from(from.duration_ms)) as u32;
    let out_start = sample_frame(point.saturating_sub(from.offset_ms)).min(from.frames());
    let in_start = sample_frame(config.cue_in_ms).min(to.frames());
    let lead = out_start.min(sample_frame(2400));
    let blend = sample_frame(config.length_ms).max(1);
    let after = sample_frame(2400).min(to.frames().saturating_sub(in_start + blend));
    let out_shape = config.shape(false);
    let in_shape = config.shape(true);
    let out_level = clip_level(from, out_start, blend);
    let in_level = clip_level(to, in_start, blend);
    let floor = out_level.min(in_level);
    let trim = |level: f32| if floor > 0.0 { (floor / level).clamp(0.5, 1.0) } else { 1.0 };
    let out_trim = trim(out_level);
    let in_trim = trim(in_level);
    let mut out_filter = Filter::default();
    let mut in_filter = Filter::default();
    let mut samples = Vec::with_capacity((lead + blend + after) * CHANNELS as usize);
    for frame in 0..lead + blend + after {
        let progress = (frame.saturating_sub(lead) as f32 / blend as f32).min(1.0);
        for ch in 0..CHANNELS as usize {
            let a = from.at(out_start - lead + frame, ch);
            let b = if frame >= lead { to.at(in_start + frame - lead, ch) } else { 0.0 };
            let a = out_filter.sample(a, ch, RATE, out_shape, false, progress);
            let b = in_filter.sample(b, ch, RATE, in_shape, true, progress);
            samples.push(a * out_trim * out_shape.gain(1.0 - progress) + b * in_trim * in_shape.gain(progress));
        }
    }
    let peak = samples.iter().fold(0.0_f32, |peak, sample| peak.max(sample.abs()));
    if peak > 0.97 {
        // One gain for the whole preview avoids a limiter pumping between the songs.
        for sample in &mut samples { *sample *= 0.97 / peak; }
    }
    samples
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn settings_are_bounded_by_the_two_files() {
        let config = Transition { length_ms: 999_000, before_end_ms: 50_000, cue_in_ms: 50_000, ..Default::default() }.bounded(60_000, 3800);
        assert_eq!(config.length_ms, 3800);
        assert_eq!(config.start_ms(60_000), 36_000);
        assert_eq!(config.cue_in_ms, 0);
        let shape = Shape { curve: Curve::Late, effect: Effect::HighPass, eq: Eq::Bass, partner: Some(Curve::Smooth) };
        let (decoded, length) = Shape::decode(shape.encode(12_000) | (1 << 31));
        assert_eq!((decoded.curve, decoded.effect, decoded.eq, decoded.partner, length), (Curve::Late, Effect::HighPass, Eq::Bass, Some(Curve::Smooth), 12_000));
    }

    #[test]
    fn all_modes_keep_both_tracks_audible_through_a_controlled_blend() {
        for mode in Mode::ALL {
            let plan = mode.apply(Transition::default());
            for step in 1..100 {
                let t = step as f32 / 100.0;
                let a = plan.shape(false).gain(1.0 - t);
                let b = plan.shape(true).gain(t);
                assert!(a > 0.0 && b > 0.0, "{mode:?} at {t}: {a}, {b}");
                assert!((0.84..=1.001).contains(&(a * a + b * b)), "{mode:?} at {t}");
            }
            assert_eq!(plan.shape(false).gain(1.0), 1.0);
            assert_eq!(plan.shape(true).gain(1.0), 1.0);
        }
    }

    #[test]
    fn preview_contains_the_outgoing_clip_and_the_incoming_clip_at_the_selected_cue() {
        let clip = |samples| Clip { samples, offset_ms: 0, duration_ms: 5000, peaks: Vec::new(), bpm: None, key: None, silence_ms: 0, natural_fade_ms: 0 };
        let frames = 5 * RATE as usize * CHANNELS as usize;
        let a = clip(vec![0.4; frames]);
        let mut b = clip(vec![0.8; frames]);
        b.samples[..2 * RATE as usize * CHANNELS as usize].fill(-0.8);
        let config = Transition { length_ms: 1000, before_end_ms: 1500, cue_in_ms: 2000, ..Default::default() };
        let output = preview(&a, &b, config);
        assert_eq!(output[0], 0.4);
        assert!((*output.last().unwrap() - 0.4).abs() < 0.003);
        assert!(output.iter().all(|sample| *sample > 0.0));
        // Both positive sources are present through the middle, with no dip or clip.
        let center = ((2400 + 500) * RATE as usize / 1000) * CHANNELS as usize;
        assert!(output[center] > 0.48 && output[center] < 0.65);
    }
}
