use std::num::{NonZeroU16, NonZeroU32};
use std::sync::Arc;
use std::time::Duration;

use rodio::{Source, source::UniformSourceIterator};

use crate::{mix::{CHANNELS, CLIP_MS, Clip, RATE, TrackInfo}, stream::{self, Shared}};

pub fn analyze(shared: Arc<Shared>, outgoing: bool, known_ms: u32) -> anyhow::Result<Clip> {
    let duration_ms = u32::try_from(shared.duration_ms).unwrap_or(u32::MAX);
    let mut decoder = stream::decoder(shared, true)?;
    let duration_ms = decoder.total_duration().map(|d| d.as_millis() as u32).filter(|&d| d > 0)
        .or((duration_ms > 0).then_some(duration_ms)).unwrap_or(known_ms);
    anyhow::ensure!(duration_ms > 0, "unknown song duration");
    let offset_ms = if outgoing { duration_ms.saturating_sub(CLIP_MS) } else { 0 };
    if offset_ms > 0 {
        decoder.try_seek(Duration::from_millis(u64::from(offset_ms)))?;
    }
    let samples = opening_sample(decoder);
    anyhow::ensure!(!samples.is_empty(), "no samples in cue window");
    let energy = energy(&samples);
    let peaks = samples.chunks((samples.len().div_ceil(168)).max(1))
        .map(|window| window.iter().fold(0.0_f32, |top, x| top.max(x.abs())))
        .collect();
    let info = TrackInfo { bpm: bpm(&energy), key: key(&samples) };
    let (silence_ms, natural_fade_ms) = if outgoing {
        let levels: Vec<_> = energy.chunks(5).map(|w| {
            20.0 * (w.iter().copied().sum::<f32>() / w.len() as f32).exp_m1().log10()
        }).collect();
        let tail = super::Tail::measure(&levels, super::TAIL_WINDOW);
        (tail.silence.as_millis() as u32, tail.fade.as_millis() as u32)
    } else {
        (energy.iter().take(800).take_while(|x| **x <= 0.001).count() as u32 * 10, 0)
    };
    Ok(Clip { samples, offset_ms, duration_ms, peaks, bpm: info.bpm, key: info.note(), silence_ms, natural_fade_ms })
}

/// Analyze a short sample without indexing the full song or keeping a waveform.
pub fn track_info(shared: Arc<Shared>) -> anyhow::Result<TrackInfo> {
    let samples = opening_sample(stream::decoder(shared, false)?);
    anyhow::ensure!(!samples.is_empty(), "no samples for track analysis");
    Ok(TrackInfo { bpm: bpm(&energy(&samples)), key: key(&samples) })
}

fn opening_sample(decoder: impl Source<Item = f32>) -> Vec<f32> {
    let channels = NonZeroU16::new(CHANNELS).unwrap();
    let rate = NonZeroU32::new(RATE).unwrap();
    let cap = CLIP_MS as usize * RATE as usize / 1000 * CHANNELS as usize;
    UniformSourceIterator::new(decoder, channels, rate).take(cap).collect()
}

fn energy(samples: &[f32]) -> Vec<f32> {
    let step = CHANNELS as usize * RATE as usize / 100;
    samples.chunks(step).map(|window| {
        let rms = (window.iter().map(|&x| x * x).sum::<f32>() / window.len() as f32).sqrt();
        rms.ln_1p()
    }).collect()
}

fn bpm(energy: &[f32]) -> Option<u16> {
    let mut onsets: Vec<_> = energy.windows(2).map(|w| (w[1] - w[0]).max(0.0)).collect();
    if onsets.len() < 360 {
        return None;
    }
    let mean = onsets.iter().sum::<f32>() / onsets.len() as f32;
    for peak in &mut onsets { *peak = (*peak - mean).max(0.0); }
    let corr = |lag: usize| {
        let a = &onsets[lag..];
        let b = &onsets[..onsets.len() - lag];
        let (dot, aa, bb) = a.iter().zip(b).fold((0.0, 0.0, 0.0), |(dot, aa, bb), (&x, &y)| {
            (dot + x * y, aa + x * x, bb + y * y)
        });
        dot / (aa * bb).sqrt().max(1e-8)
    };
    let (lag, score) = (32..=93).map(|lag| (lag, corr(lag) + 0.35 * corr(lag * 2)))
        .max_by(|a, b| a.1.total_cmp(&b.1))?;
    (score > 0.28).then(|| (6000.0 / lag as f32).round() as u16)
}

fn key(samples: &[f32]) -> Option<u8> {
    const N: usize = 4096;
    let fft = realfft::RealFftPlanner::<f32>::new().plan_fft_forward(N);
    let mut bins = fft.make_output_vec();
    let mut scratch = fft.make_scratch_vec();
    let mut input = fft.make_input_vec();
    let window: Vec<_> = (0..N).map(|i| 0.5 - (std::f32::consts::TAU * i as f32 / N as f32).cos() * 0.5).collect();
    let mut chroma = [0.0_f32; 12];
    let bins_per_hz = N as f32 / RATE as f32;
    for part in samples.chunks_exact(N * 2).step_by(3).take(48) {
        for (i, stereo) in part.chunks_exact(2).enumerate() {
            input[i] = (stereo[0] + stereo[1]) * 0.5 * window[i];
        }
        fft.process_with_scratch(&mut input, &mut bins, &mut scratch).ok()?;
        for k in (55.0 * bins_per_hz).ceil() as usize..(1800.0 * bins_per_hz) as usize {
            let level = bins[k].norm_sqr();
            if level > bins[k - 1].norm_sqr() && level > bins[k + 1].norm_sqr() {
                let hz = k as f32 / bins_per_hz;
                let note = (69.0 + 12.0 * (hz / 440.0).log2()).round() as i32;
                chroma[note.rem_euclid(12) as usize] += level.sqrt();
            }
        }
    }
    let weight = |root: usize, minor: bool| {
        let note = |offset| chroma[(root + offset) % 12];
        note(0) + 0.75 * note(if minor { 3 } else { 4 }) + 0.65 * note(7) + 0.23 * (note(2) + note(5))
    };
    let mut candidates: Vec<_> = (0..24).map(|i| (i, weight(i % 12, i >= 12))).collect();
    candidates.sort_by(|a, b| b.1.total_cmp(&a.1));
    let [(best, score), (_, runner_up), ..] = &candidates[..] else { return None };
    (*score > 1.0 && *score > *runner_up * 1.045).then_some(*best as u8)
}
