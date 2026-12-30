//! Who is speaking.
//!
//! Each utterance gets a quick label from its voice print as soon as it ends. A full pass over the recording is far
//! more accurate, so it runs at the end, and while recording as well when a GPU makes it cheap.

use crate::{SR, asr::Word};
use anyhow::{Result, anyhow};
use speakrs::{
    DiarizationPipeline, ExecutionMode,
    inference::{EmbeddingModel, SegmentationModel},
};
use std::{
    collections::HashMap,
    path::{Path, PathBuf},
};

/// Cosine similarity above which an utterance belongs to a known voice.
const SAME: f32 = 0.45;
/// Shorter utterances carry too little voice to start a new speaker.
const MIN_NEW: usize = SR * 15 / 10;
const MIN_EMBED: usize = SR * 6 / 10;
/// The voice model hears 10 s at most.
const MAX_EMBED: usize = SR * 10;

#[cfg(target_os = "macos")]
pub const FAST: ExecutionMode = ExecutionMode::CoreMl;
#[cfg(target_os = "android")]
pub const FAST: ExecutionMode = ExecutionMode::Cpu;
#[cfg(not(any(target_os = "macos", target_os = "android")))]
pub const FAST: ExecutionMode = ExecutionMode::Cuda;

fn segmentation(dir: &Path, step: f32, mode: ExecutionMode) -> Result<SegmentationModel> {
    SegmentationModel::with_mode(dir.join("segmentation-3.0.onnx"), step, mode).map_err(|e| anyhow!("{e}"))
}

fn embedding(dir: &Path, mode: ExecutionMode) -> Result<EmbeddingModel> {
    EmbeddingModel::with_mode(dir.join("wespeaker-voxceleb-resnet34.onnx"), mode).map_err(|e| anyhow!("{e}"))
}

#[derive(Clone, Debug)]
pub struct Turn {
    pub start: f32,
    pub end: f32,
    pub speaker: usize,
}

/// The full pipeline (pyannote community-1), on the fastest device that works.
pub struct Diarizer {
    dir: PathBuf,
    seg: SegmentationModel,
    emb: EmbeddingModel,
    pub fast: bool,
}

impl Diarizer {
    pub fn open(dir: &Path) -> Result<Self> {
        if matches!(FAST, ExecutionMode::Cpu) {
            return Self::open_on(dir, FAST);
        }
        // a driver may load the models and still fail to run them, so they are tried on silence
        let fast = Self::open_on(dir, FAST).and_then(|mut d| d.run(&vec![0.0; SR * 11]).map(|_| d));
        fast.or_else(|e| {
            log::info!("no accelerated diarization: {e:#}");
            Self::open_on(dir, ExecutionMode::Cpu)
        })
    }

    pub fn open_on(dir: &Path, mode: ExecutionMode) -> Result<Self> {
        let fast = !matches!(mode, ExecutionMode::Cpu);
        // half the windows cost 0.1 to 0.4 points of error, and a CPU needs the time
        let step = if fast { 1.0 } else { 2.0 };
        Ok(Self { dir: dir.into(), seg: segmentation(dir, step, mode)?, emb: embedding(dir, mode)?, fast })
    }

    pub fn run(&mut self, audio: &[f32]) -> Result<Vec<Turn>> {
        if audio.len() < SR {
            return Ok(vec![]);
        }
        let r = DiarizationPipeline::new(&mut self.seg, &mut self.emb, &self.dir)
            .and_then(|mut p| p.run(audio))
            .map_err(|e| anyhow!("{e}"))?;
        let mut t: Vec<Turn> = r
            .discrete_diarization
            .to_segments()
            .into_iter()
            .map(|s| Turn {
                start: s.start as f32,
                end: s.end as f32,
                speaker: s.speaker.rsplit('_').next().and_then(|n| n.parse().ok()).unwrap_or(0),
            })
            .collect();
        t.sort_by(|a, b| a.start.total_cmp(&b.start));
        Ok(t)
    }
}

/// An utterance the online labeller has seen.
pub struct Heard {
    pub id: u32,
    pub start: f32,
    pub end: f32,
    pub speaker: Option<usize>,
    print: Option<Vec<f32>>,
}

/// Labels utterances of one track as they end.
pub struct OnlineSpeakers {
    model: EmbeddingModel,
    voices: HashMap<usize, Vec<f32>>,
    next: usize,
    pub heard: Vec<Heard>,
}

fn unit(v: &[f32]) -> Vec<f32> {
    let n = v.iter().map(|x| x * x).sum::<f32>().sqrt().max(1e-9);
    v.iter().map(|x| x / n).collect()
}

fn dot(a: &[f32], b: &[f32]) -> f32 {
    a.iter().zip(b).map(|(x, y)| x * y).sum()
}

fn add(voices: &mut HashMap<usize, Vec<f32>>, id: usize, print: &[f32], weight: f32) {
    let sum = voices.entry(id).or_insert_with(|| vec![0.0; print.len()]);
    sum.iter_mut().zip(print).for_each(|(s, x)| *s += x * weight);
}

impl OnlineSpeakers {
    pub fn open(dir: &Path, fast: bool) -> Result<Self> {
        let model = embedding(dir, if fast { FAST } else { ExecutionMode::Cpu })?;
        Ok(Self { model, voices: HashMap::new(), next: 0, heard: vec![] })
    }

    fn print(&mut self, audio: &[f32]) -> Option<Vec<f32>> {
        if audio.len() < MIN_EMBED {
            return None;
        }
        let skip = audio.len().saturating_sub(MAX_EMBED) / 2;
        let e = self.model.embed(&audio[skip..audio.len() - skip]).ok()?;
        e.iter().all(|v| v.is_finite()).then(|| unit(e.as_slice().unwrap()))
    }

    /// Speaker number of an utterance; None while nobody is known and the audio is too short to tell.
    pub fn assign(&mut self, id: u32, start: f32, end: f32, audio: &[f32]) -> Option<usize> {
        let last = self.heard.last().and_then(|h| h.speaker);
        let print = self.print(audio);
        let speaker = match &print {
            None => last,
            Some(p) => {
                let best = self
                    .voices
                    .iter()
                    .map(|(i, v)| (*i, dot(p, &unit(v))))
                    .max_by(|a, b| a.1.total_cmp(&b.1));
                Some(match best {
                    Some((i, s)) if s >= SAME || audio.len() < MIN_NEW => i,
                    _ => {
                        self.next += 1;
                        self.next - 1
                    }
                })
            }
        };
        if let (Some(p), Some(s)) = (&print, speaker) {
            add(&mut self.voices, s, p, end - start);
        }
        self.heard.push(Heard { id, start, end, speaker, print });
        speaker
    }

    /// Takes over the result of a full pass. Returns the utterances whose speaker changed.
    pub fn correct(&mut self, turns: &[Turn], until: f32) -> Vec<(u32, Option<usize>)> {
        let old: Vec<(f32, f32, usize)> =
            self.heard.iter().filter_map(|h| h.speaker.map(|s| (h.start, h.end, s))).collect();
        let map = rename(turns, &old, &mut self.next);
        let mut changed = vec![];
        self.voices.clear();
        for h in &mut self.heard {
            if h.end <= until
                && let Some(s) = majority(turns, h.start, h.end).map(|s| map[&s])
                && h.speaker != Some(s)
            {
                h.speaker = Some(s);
                changed.push((h.id, h.speaker));
            }
            if let (Some(p), Some(s)) = (&h.print, h.speaker) {
                add(&mut self.voices, s, p, h.end - h.start);
            }
        }
        changed
    }
}

fn overlap(a: (f32, f32), b: (f32, f32)) -> f32 {
    (a.1.min(b.1) - a.0.max(b.0)).max(0.0)
}

fn majority(turns: &[Turn], start: f32, end: f32) -> Option<usize> {
    let mut by: HashMap<usize, f32> = HashMap::new();
    for t in turns {
        *by.entry(t.speaker).or_default() += overlap((t.start, t.end), (start, end));
    }
    by.into_iter().filter(|x| x.1 > 0.0).max_by(|a, b| a.1.total_cmp(&b.1)).map(|x| x.0)
}

/// Names the speakers of a full pass after the labels already shown, by shared speaking time. New ones get new
/// numbers.
pub fn rename(turns: &[Turn], old: &[(f32, f32, usize)], next: &mut usize) -> HashMap<usize, usize> {
    let mut shared: HashMap<(usize, usize), f32> = HashMap::new();
    for t in turns {
        for o in old {
            let s = overlap((t.start, t.end), (o.0, o.1));
            if s > 0.0 {
                *shared.entry((t.speaker, o.2)).or_default() += s;
            }
        }
    }
    let mut pairs: Vec<_> = shared.into_iter().collect();
    pairs.sort_by(|a, b| b.1.total_cmp(&a.1).then(a.0.cmp(&b.0)));
    let mut map = HashMap::new();
    let mut used = vec![];
    for ((new, old), _) in pairs {
        if !map.contains_key(&new) && !used.contains(&old) {
            map.insert(new, old);
            used.push(old);
        }
    }
    for t in turns {
        map.entry(t.speaker).or_insert_with(|| {
            *next += 1;
            *next - 1
        });
    }
    map
}

/// Cuts an utterance where the speaker changes. Runs too short to be a real turn join their neighbour.
pub fn split(words: Vec<Word>, turns: &[Turn]) -> Vec<(Option<usize>, Vec<Word>)> {
    let who = |w: &Word| {
        let mid = (w.start + w.end) / 2.0;
        turns
            .iter()
            .map(|t| {
                let off = (t.start - mid).max(mid - t.end).max(0.0);
                (t, off)
            })
            .filter(|x| x.1 < 0.6)
            // nearest turn; inside overlapping speech the shorter turn is the interjection
            .min_by(|a, b| a.1.total_cmp(&b.1).then((a.0.end - a.0.start).total_cmp(&(b.0.end - b.0.start))))
            .map(|x| x.0.speaker)
    };
    let mut runs: Vec<(Option<usize>, Vec<Word>)> = vec![];
    for w in words {
        let s = who(&w).or(runs.last().and_then(|r| r.0));
        match runs.last_mut() {
            Some(r) if r.0 == s || r.0.is_none() => {
                r.0 = s;
                r.1.push(w);
            }
            _ => runs.push((s, vec![w])),
        }
    }
    // The model is off by a word or two; people change at the end of a sentence or in a pause.
    for i in 1..runs.len() {
        let [a, b] = &mut runs[i - 1..=i] else { unreachable!() };
        let at = a.1.len();
        let all: Vec<Word> = a.1.iter().chain(&b.1).cloned().collect();
        let fits = |k: &usize| all[k - 1].text.ends_with(['.', '?', '!']) || all[*k].start - all[k - 1].end > 0.3;
        let near = (at.saturating_sub(3).max(1)..(at + 4).min(all.len())).filter(fits).min_by_key(|k| k.abs_diff(at));
        if let Some(k) = near {
            let mut all = all;
            b.1 = all.split_off(k);
            a.1 = all;
        }
    }
    let mut out: Vec<(Option<usize>, Vec<Word>)> = vec![];
    for r in runs {
        let short = r.1.len() < 2 || r.1.last().unwrap().end - r.1[0].start < 0.5;
        match out.last_mut() {
            Some(o) if short || o.0 == r.0 => o.1.extend(r.1),
            _ => out.push(r),
        }
    }
    // a short first run had no neighbour yet
    if out.len() > 1 && (out[0].1.len() < 2 || out[0].1.last().unwrap().end - out[0].1[0].start < 0.5) {
        let first = out.remove(0);
        out[0].1.splice(0..0, first.1);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn t(start: f32, end: f32, speaker: usize) -> Turn {
        Turn { start, end, speaker }
    }
    fn words(n: usize) -> Vec<Word> {
        (0..n).map(|i| Word { text: i.to_string(), start: i as f32, end: i as f32 + 0.8 }).collect()
    }

    #[test]
    fn keeps_shown_numbers_and_adds_new_ones() {
        let turns = [t(0.0, 5.0, 1), t(5.0, 9.0, 0), t(9.0, 12.0, 2)];
        let mut next = 2;
        let m = rename(&turns, &[(0.0, 5.0, 0), (5.0, 9.0, 1)], &mut next);
        assert_eq!((m[&1], m[&0], m[&2], next), (0, 1, 2, 3));
    }

    #[test]
    fn splits_where_the_speaker_changes() {
        let r = split(words(8), &[t(0.0, 3.9, 0), t(4.0, 8.0, 1)]);
        assert_eq!(r.iter().map(|r| (r.0, r.1.len())).collect::<Vec<_>>(), [(Some(0), 4), (Some(1), 4)]);
    }

    #[test]
    fn the_change_moves_to_the_end_of_the_sentence() {
        let mut w = words(8);
        w[2].text = "xong.".into();
        let r = split(w, &[t(0.0, 3.9, 0), t(4.0, 8.0, 1)]);
        assert_eq!(r.iter().map(|r| r.1.len()).collect::<Vec<_>>(), [3, 5]);
    }

    #[test]
    fn one_word_is_not_a_turn() {
        let r = split(words(6), &[t(0.0, 2.9, 0), t(3.0, 3.9, 1), t(4.0, 6.0, 0)]);
        assert_eq!(r.len(), 1);
        assert_eq!(r[0].1.len(), 6);
        assert_eq!(split(words(3), &[])[0].0, None);
    }
}
