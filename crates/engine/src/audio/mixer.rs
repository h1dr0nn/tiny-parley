//! Puts the packets of all tracks on one clock.
//!
//! Devices start at different times, loopback sources send nothing while nothing plays, and device clocks drift. The
//! mixer keeps every track as long as the wall clock says it should be: gaps become silence, excess is dropped. The
//! output is 10 ms frames, the same count for every track, with the echo of the played sound removed from the
//! microphone.

use super::HI;
use sonora::{
    AudioProcessing, Config, StreamConfig,
    config::{EchoCanceller, HighPassFilter},
};
use std::{
    collections::VecDeque,
    time::{Duration, Instant},
};

pub const FRAME: usize = HI / 100;
/// How late a packet may arrive before its place is filled with silence.
const LATENCY: usize = HI * 15 / 100;
const DRIFT: usize = HI / 5;

struct Track {
    buf: VecDeque<f32>,
    /// Samples already sent out.
    sent: usize,
    level: f32,
}

pub struct Mixer {
    tracks: Vec<Track>,
    mics: Vec<bool>,
    /// The microphone whose echo is removed: the first one.
    mic: Option<usize>,
    apm: Option<AudioProcessing>,
    start: Instant,
    paused: Duration,
    pause_at: Option<Instant>,
}

impl Mixer {
    pub fn new(mics: &[bool]) -> Self {
        let mic = mics.iter().position(|m| *m);
        let far = mics.iter().any(|m| !*m);
        let apm = (mic.is_some() && far).then(|| {
            AudioProcessing::builder()
                .config(Config {
                    echo_canceller: Some(EchoCanceller::default()),
                    high_pass_filter: Some(HighPassFilter::default()),
                    ..Default::default()
                })
                .capture_config(StreamConfig::new(HI as u32, 1))
                .render_config(StreamConfig::new(HI as u32, 1))
                .build()
        });
        Self {
            tracks: mics.iter().map(|_| Track { buf: VecDeque::new(), sent: 0, level: 0.0 }).collect(),
            mics: mics.to_vec(),
            mic,
            apm,
            start: Instant::now(),
            paused: Duration::ZERO,
            pause_at: None,
        }
    }

    fn clock(&self, at: Instant) -> usize {
        let run = at.saturating_duration_since(self.start).saturating_sub(self.paused);
        (run.as_secs_f64() * HI as f64) as usize
    }

    pub fn elapsed(&self) -> f32 {
        self.clock(self.pause_at.unwrap_or_else(Instant::now)) as f32 / HI as f32
    }

    pub fn set_paused(&mut self, paused: bool) {
        match (paused, self.pause_at) {
            (true, None) => self.pause_at = Some(Instant::now()),
            (false, Some(t)) => {
                self.paused += t.elapsed();
                self.pause_at = None;
            }
            _ => {}
        }
    }

    pub fn push(&mut self, track: usize, samples: &[f32], at: Instant) {
        if self.pause_at.is_some() {
            return;
        }
        let want = self.clock(at);
        let t = &mut self.tracks[track];
        let have = t.sent + t.buf.len() + samples.len();
        if want > have + DRIFT {
            t.buf.extend(std::iter::repeat_n(0.0, want - have));
        }
        let extra = have.saturating_sub(want + DRIFT).min(samples.len());
        t.buf.extend(&samples[extra..]);
    }

    /// Frames that are due. `last`: also the ones still inside the latency margin.
    pub fn pull(&mut self, last: bool, mut frame: impl FnMut(&[Vec<f32>])) {
        let due = self.clock(self.pause_at.unwrap_or_else(Instant::now)).saturating_sub(if last { 0 } else { LATENCY });
        while self.tracks[0].sent + FRAME <= due {
            let mut out: Vec<Vec<f32>> = self
                .tracks
                .iter_mut()
                .map(|t| {
                    let n = t.buf.len().min(FRAME);
                    let mut f: Vec<f32> = t.buf.drain(..n).collect();
                    f.resize(FRAME, 0.0);
                    t.sent += FRAME;
                    f
                })
                .collect();
            if let (Some(mic), Some(apm)) = (self.mic, self.apm.as_mut()) {
                let mut far = vec![0.0; FRAME];
                for (i, f) in out.iter().enumerate() {
                    // another microphone hears the same room, not the loudspeakers' signal
                    if !self.mics[i] {
                        far.iter_mut().zip(f).for_each(|(a, b)| *a += b);
                    }
                }
                let mut sink = vec![0.0; FRAME];
                let mut clean = vec![0.0; FRAME];
                let ok = apm.process_render_f32(&[&far], &mut [&mut sink]).is_ok()
                    && apm.process_capture_f32(&[&out[mic]], &mut [&mut clean]).is_ok();
                if ok {
                    out[mic] = clean;
                }
            }
            for (t, f) in self.tracks.iter_mut().zip(&out) {
                let rms = (f.iter().map(|x| x * x).sum::<f32>() / FRAME as f32).sqrt();
                t.level = (t.level * 0.85).max(rms);
            }
            frame(&out);
        }
    }

    /// Loudness of every track, 0 to 1 on a scale that fits speech.
    pub fn levels(&self) -> Vec<f32> {
        self.tracks.iter().map(|t| ((20.0 * t.level.max(1e-6).log10() + 60.0) / 50.0).clamp(0.0, 1.0)).collect()
    }
}

/// 48 kHz to 16 kHz with a windowed-sinc low-pass.
pub struct Decimator {
    taps: [f32; 49],
    hist: Vec<f32>,
}

impl Default for Decimator {
    fn default() -> Self {
        let mut taps = [0f32; 49];
        for (i, t) in taps.iter_mut().enumerate() {
            let x = i as f32 - 24.0;
            let w = 0.54 - 0.46 * (2.0 * std::f32::consts::PI * i as f32 / 48.0).cos();
            let fc = 7400.0 / HI as f32;
            let s = if x == 0.0 {
                2.0 * fc
            } else {
                (2.0 * std::f32::consts::PI * fc * x).sin() / (std::f32::consts::PI * x)
            };
            *t = s * w;
        }
        let sum: f32 = taps.iter().sum();
        taps.iter_mut().for_each(|t| *t /= sum);
        Self { taps, hist: vec![0.0; 48] }
    }
}

impl Decimator {
    /// `x`: a multiple of 3 samples.
    pub fn run(&mut self, x: &[f32]) -> Vec<f32> {
        debug_assert!(x.len().is_multiple_of(3));
        self.hist.extend_from_slice(x);
        let out = (0..x.len() / 3)
            .map(|i| self.hist[i * 3..i * 3 + 49].iter().zip(&self.taps).map(|(a, b)| a * b).sum())
            .collect();
        self.hist.drain(..x.len());
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn silence_fills_a_track_that_sends_nothing() {
        let mut m = Mixer::new(&[true, false]);
        std::thread::sleep(Duration::from_millis(400));
        m.push(0, &vec![0.5; HI * 4 / 10], Instant::now());
        let mut n = 0;
        m.pull(true, |f| {
            assert_eq!((f[0].len(), f[1].len()), (FRAME, FRAME));
            assert!(f[1].iter().all(|x| *x == 0.0));
            n += 1;
        });
        assert!((39..60).contains(&n), "{n}");
    }

    #[test]
    fn late_audio_lands_at_its_own_time() {
        let mut m = Mixer::new(&[false]);
        std::thread::sleep(Duration::from_millis(600));
        m.push(0, &[1.0; 4800], Instant::now());
        let mut all = vec![];
        m.pull(true, |f| all.extend_from_slice(&f[0]));
        let first = all.iter().position(|x| *x > 0.0).unwrap() as f32 / HI as f32;
        assert!((0.45..0.62).contains(&first), "{first}");
    }

    #[test]
    fn pause_takes_no_time() {
        let mut m = Mixer::new(&[false]);
        m.set_paused(true);
        std::thread::sleep(Duration::from_millis(300));
        m.push(0, &[1.0; 4800], Instant::now());
        m.set_paused(false);
        assert!(m.elapsed() < 0.05);
    }

    #[test]
    fn decimator_keeps_speech_and_drops_aliases() {
        let tone = |hz: f32| -> f32 {
            let x: Vec<f32> =
                (0..HI).map(|i| (2.0 * std::f32::consts::PI * hz * i as f32 / HI as f32).sin()).collect();
            let y = Decimator::default().run(&x);
            assert_eq!(y.len(), 16_000);
            (y[1000..].iter().map(|v| v * v).sum::<f32>() / (y.len() - 1000) as f32).sqrt()
        };
        assert!((tone(1000.0) - 0.707).abs() < 0.02);
        assert!(tone(12_000.0) < 0.01);
    }
}
