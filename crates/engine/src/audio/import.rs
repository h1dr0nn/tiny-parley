//! Reads the sound of audio and video files as mono at the archive rate.

use super::HI;
use anyhow::{Context, Result, anyhow, bail};
use ropus::DecodeMode;
use std::{f64::consts::PI, fs::File, path::Path};
use symphonia::core::{
    codecs::audio::{AudioDecoder, AudioDecoderOptions, well_known::CODEC_ID_OPUS},
    errors::Error,
    formats::{FormatReader, TrackType, probe::Hint},
    io::MediaSourceStream,
    packet::Packet,
};

/// 120 ms, the longest an Opus packet can be.
const OPUS_MOST: usize = HI * 120 / 1000;

enum Decoder {
    Opus { d: ropus::Decoder, channels: usize, pcm: Vec<f32> },
    Other(Box<dyn AudioDecoder>),
}

pub struct Reader {
    format: Box<dyn FormatReader>,
    track: u32,
    decoder: Decoder,
    /// What the file says; not every file does.
    pub secs: Option<f32>,
    resampler: Option<Resampler>,
    buf: Vec<f32>,
}

impl Reader {
    pub fn open(path: &Path) -> Result<Self> {
        let file = File::open(path).context("the file cannot be opened")?;
        let mut hint = Hint::new();
        if let Some(e) = path.extension().and_then(|e| e.to_str()) {
            hint.with_extension(e);
        }
        let stream = MediaSourceStream::new(Box::new(file), Default::default());
        let format = symphonia::default::get_probe()
            .probe(&hint, stream, Default::default(), Default::default())
            .map_err(|e| anyhow!("unknown kind of file: {e}"))?;
        let track = format.default_track(TrackType::Audio).context("the file has no sound")?;
        let params = track.codec_params.as_ref().and_then(|p| p.audio()).context("unknown kind of file: no codec")?;
        let rate = params.sample_rate;
        let secs = match (track.time_base, track.duration, track.num_frames, rate) {
            (Some(b), Some(d), _, _) => b.calc_duration(d).map(|t| t.as_secs_f64() as f32),
            (_, _, Some(n), Some(r)) if r > 0 => Some((n as f64 / f64::from(r)) as f32),
            _ => None,
        };
        let decoder = if params.codec == CODEC_ID_OPUS {
            // more than two channels are rare, and the decoder mixes down to what it is asked for
            let channels = params.channels.as_ref().map_or(2, |c| c.count());
            let (channels, layout) = match channels {
                1 => (1, ropus::Channels::Mono),
                2 => (2, ropus::Channels::Stereo),
                n => bail!("unknown kind of file: Opus with {n} channels"),
            };
            let d = ropus::Decoder::new(HI as u32, layout).map_err(|e| anyhow!("unknown kind of file: {e}"))?;
            Decoder::Opus { d, channels, pcm: vec![0.0; OPUS_MOST * channels] }
        } else {
            let d = symphonia::default::get_codecs()
                .make_audio_decoder(params, &AudioDecoderOptions::default())
                .map_err(|e| anyhow!("unknown kind of file: {e}"))?;
            Decoder::Other(d)
        };
        let track = track.id;
        Ok(Self { format, track, decoder, secs, resampler: None, buf: vec![] })
    }

    /// Adds the next piece to `out`. False at the end of the file. A damaged piece is left out; a file that was cut off
    /// ends where it was cut.
    pub fn next(&mut self, out: &mut Vec<f32>) -> Result<bool> {
        let packet = loop {
            match self.format.next_packet() {
                Ok(Some(p)) if p.track_id == self.track => break p,
                Ok(Some(_)) => {}
                Ok(None) | Err(Error::ResetRequired) => return Ok(false),
                Err(Error::IoError(e)) if e.kind() == std::io::ErrorKind::UnexpectedEof => return Ok(false),
                Err(Error::DecodeError(e)) => {
                    log::warn!("import: {e}");
                    return Ok(false);
                }
                Err(e) => return Err(anyhow!("the file cannot be read: {e}")),
            }
        };
        let Some((rate, mono)) = self.decode(&packet)? else { return Ok(true) };
        if rate == HI {
            out.extend(mono);
            return Ok(true);
        }
        if self.resampler.as_ref().is_none_or(|r| r.from != rate) {
            self.resampler = Some(Resampler::new(rate));
        }
        self.resampler.as_mut().unwrap().run(&mono, out);
        Ok(true)
    }

    fn decode(&mut self, packet: &Packet) -> Result<Option<(usize, Vec<f32>)>> {
        let (rate, channels, samples) = match &mut self.decoder {
            Decoder::Opus { d, channels, pcm } => match d.decode_float(&packet.data, pcm, DecodeMode::Normal) {
                Ok(n) => (HI, *channels, &pcm[..n * *channels]),
                Err(e) => {
                    log::warn!("import: {e}");
                    return Ok(None);
                }
            },
            Decoder::Other(d) => match d.decode(packet) {
                Ok(a) => {
                    self.buf.clear();
                    a.copy_to_vec_interleaved(&mut self.buf);
                    (a.spec().rate() as usize, a.spec().channels().count(), &self.buf[..])
                }
                Err(Error::DecodeError(_) | Error::IoError(_)) => return Ok(None),
                Err(e) => return Err(anyhow!("the file cannot be read: {e}")),
            },
        };
        if rate == 0 || channels == 0 || samples.is_empty() {
            return Ok(None);
        }
        let scale = 1.0 / channels as f32;
        Ok(Some((rate, samples.chunks_exact(channels).map(|f| f.iter().sum::<f32>() * scale).collect())))
    }
}

/// Any rate to the archive rate with a windowed-sinc low-pass, one row of taps for each position between two samples.
struct Resampler {
    from: usize,
    up: usize,
    down: usize,
    taps: Vec<Vec<f32>>,
    hist: Vec<f32>,
    /// Where the next sample falls, in input samples and `up`-ths of one, counted from the start of `hist`.
    at: usize,
    phase: usize,
}

impl Resampler {
    fn new(from: usize) -> Self {
        let g = gcd(from, HI);
        let (up, down) = (HI / g, from / g);
        // nothing above what both rates can hold
        let cut = 0.46 * (HI as f64 / from as f64).min(1.0);
        let half = (16.0 * 0.5 / cut).ceil() as usize;
        let taps = (0..up)
            .map(|p| {
                let mut row: Vec<f64> = (0..half * 2)
                    .map(|i| {
                        let x = i as f64 - (half as f64 - 1.0) - p as f64 / up as f64;
                        let sinc = if x.abs() < 1e-9 { 2.0 * cut } else { (2.0 * PI * cut * x).sin() / (PI * x) };
                        sinc * (0.5 + 0.5 * (PI * x / half as f64).cos())
                    })
                    .collect();
                let sum: f64 = row.iter().sum();
                row.iter_mut().for_each(|t| *t /= sum);
                row.into_iter().map(|t| t as f32).collect()
            })
            .collect();
        Self { from, up, down, taps, hist: vec![0.0; half - 1], at: 0, phase: 0 }
    }

    fn run(&mut self, x: &[f32], out: &mut Vec<f32>) {
        self.hist.extend_from_slice(x);
        let len = self.taps[0].len();
        while self.at + len <= self.hist.len() {
            out.push(self.hist[self.at..self.at + len].iter().zip(&self.taps[self.phase]).map(|(a, b)| a * b).sum());
            self.phase += self.down;
            self.at += self.phase / self.up;
            self.phase %= self.up;
        }
        let used = self.at.min(self.hist.len());
        self.hist.drain(..used);
        self.at -= used;
    }
}

fn gcd(a: usize, b: usize) -> usize {
    if b == 0 { a } else { gcd(b, a % b) }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tone(rate: usize, hz: f64, secs: usize) -> Vec<f32> {
        (0..rate * secs).map(|i| (2.0 * PI * hz * i as f64 / rate as f64).sin() as f32 * 0.5).collect()
    }

    fn all(path: &Path) -> Vec<f32> {
        let mut r = Reader::open(path).unwrap();
        let mut out = vec![];
        while r.next(&mut out).unwrap() {}
        out
    }

    #[test]
    fn keeps_length_and_pitch_at_any_rate() {
        for from in [8_000, 11_025, 16_000, 22_050, 32_000, 44_100, 96_000] {
            let (mut r, mut out) = (Resampler::new(from), vec![]);
            // pieces of odd sizes, as decoders give them
            tone(from, 440.0, 2).chunks(1021).for_each(|c| r.run(c, &mut out));
            assert!(out.len().abs_diff(HI * 2) < HI / 200, "{from}: {}", out.len());
            let want = tone(HI, 440.0, 2);
            let off = (HI / 10..HI).map(|i| (out[i] - want[i]).abs()).fold(0.0, f32::max);
            assert!(off < 0.01, "{from}: {off}");
        }
    }

    #[test]
    fn removes_what_the_new_rate_cannot_hold() {
        let (mut r, mut out) = (Resampler::new(96_000), vec![]);
        r.run(&tone(96_000, 30_000.0, 1), &mut out);
        assert!(out[HI / 10..HI / 2].iter().all(|v| v.abs() < 0.01));
    }

    #[test]
    fn mixes_a_stereo_file_and_knows_its_length() {
        let path = std::env::temp_dir().join(format!("tiny-parley-import-{}.wav", std::process::id()));
        let spec = hound::WavSpec { channels: 2, sample_rate: 44_100, bits_per_sample: 16, sample_format: hound::SampleFormat::Int };
        let mut w = hound::WavWriter::create(&path, spec).unwrap();
        for v in tone(44_100, 300.0, 3) {
            w.write_sample((v * 32767.0) as i16).unwrap();
            w.write_sample(0i16).unwrap();
        }
        w.finalize().unwrap();
        assert!((Reader::open(&path).unwrap().secs.unwrap() - 3.0).abs() < 0.01);
        let x = all(&path);
        assert!(x.len().abs_diff(HI * 3) < HI / 100);
        // half as loud: one side was silent
        let top = x[HI..HI * 2].iter().fold(0f32, |a, b| a.max(b.abs()));
        assert!((top - 0.25).abs() < 0.01, "{top}");
        std::fs::remove_file(path).unwrap();
    }

    #[test]
    fn says_no_to_other_files() {
        let path = std::env::temp_dir().join(format!("tiny-parley-import-{}.txt", std::process::id()));
        std::fs::write(&path, "not a sound ".repeat(4000)).unwrap();
        let e = Reader::open(&path).err().expect("a text file was accepted").to_string();
        assert!(e.contains("unknown kind of file"), "{e}");
        std::fs::remove_file(path).unwrap();
    }
}
