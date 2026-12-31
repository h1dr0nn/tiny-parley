//! Recordings on disk. One folder per recording, readable without the app:
//!
//! ```text
//! 2026-12-30 19.05 Weekly sync/
//!   Audio.m4a  Transcript.docx  Summary.docx
//!   data/session.json     everything the app knows
//!   data/journal.jsonl    segments written as they are spoken (only until the recording is finished)
//!   data/mix.wav, 0.wav…  raw audio (only until the recording is finished)
//! ```

use crate::asr::{Lang, LangChoice, Word, join_words};
use crate::audio::Source;
use anyhow::{Context, Result};
use parking_lot::Mutex;
use serde::{Deserialize, Serialize};
use std::{
    collections::HashMap,
    fs,
    io::Write,
    path::{Path, PathBuf},
};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Kind {
    Meeting,
    Translate,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Status {
    Recording,
    Processing,
    Ready,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Segment {
    pub id: u32,
    pub track: usize,
    pub start: f32,
    pub end: f32,
    pub lang: Lang,
    pub speaker: Option<String>,
    pub text: String,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub words: Vec<Word>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub translation: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Speaker {
    /// `track-number`; stable for the life of the recording.
    pub key: String,
    #[serde(default)]
    pub name: Option<String>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Meeting {
    pub id: String,
    pub title: String,
    /// The title is a placeholder the summary may replace.
    #[serde(default)]
    pub untitled: bool,
    pub kind: Kind,
    pub status: Status,
    /// Milliseconds since 1970.
    pub started: i64,
    pub duration: f32,
    pub lang: LangChoice,
    pub sources: Vec<Source>,
    /// Sources turned off, by their place in `sources`.
    #[serde(default)]
    pub off: Vec<usize>,
    /// What everything is translated to. None: the other language of the two.
    #[serde(default)]
    pub target: LangChoice,
    #[serde(default)]
    pub terms: Vec<String>,
    #[serde(default)]
    pub speakers: Vec<Speaker>,
    #[serde(default)]
    pub segments: Vec<Segment>,
    /// Loudness over the whole recording, 0 to 255, for the player.
    #[serde(default)]
    pub peaks: Vec<u8>,
    /// Markdown.
    #[serde(default)]
    pub summary: Option<String>,
    #[serde(default)]
    pub template: Option<String>,
    /// Why the last step did not finish, for the user.
    #[serde(default)]
    pub problem: Option<String>,
}

pub fn translate_to(target: LangChoice, lang: Lang) -> Option<Lang> {
    match target {
        None => Some(lang.other()),
        Some(t) => Some(t).filter(|t| *t != lang),
    }
}

impl Meeting {
    /// The language to translate something said in `lang` to; None if it is that language already.
    pub fn translate_to(&self, lang: Lang) -> Option<Lang> {
        translate_to(self.target, lang)
    }

    /// The language spoken for longest.
    pub fn main_lang(&self) -> Lang {
        let time = |l| self.segments.iter().filter(|s| s.lang == l).map(|s| s.end - s.start).sum::<f32>();
        if time(Lang::Vi) >= time(Lang::En) { Lang::Vi } else { Lang::En }
    }

    pub fn speaker_name(&self, key: Option<&str>, ui: Lang) -> String {
        let vi = ui == Lang::Vi;
        let Some((i, s)) = key.and_then(|k| self.speakers.iter().enumerate().find(|(_, s)| s.key == k)) else {
            return if vi { "Chưa rõ".into() } else { "Unknown".into() };
        };
        if let Some(n) = &s.name {
            return n.clone();
        }
        let n = i + 1;
        if vi { format!("Người nói {n}") } else { format!("Speaker {n}") }
    }

    /// Drops speakers nobody uses and orders the rest by first appearance.
    pub fn tidy_speakers(&mut self) {
        let mut order: Vec<String> = vec![];
        for s in &self.segments {
            if let Some(k) = &s.speaker
                && !order.contains(k)
            {
                order.push(k.clone());
            }
        }
        let mut old: HashMap<String, Speaker> =
            std::mem::take(&mut self.speakers).into_iter().map(|s| (s.key.clone(), s)).collect();
        self.speakers = order
            .into_iter()
            .map(|k| old.remove(&k).unwrap_or(Speaker { key: k, name: None }))
            .collect();
    }
}

#[derive(Clone, Debug, Serialize)]
pub struct Entry {
    pub id: String,
    pub title: String,
    pub kind: Kind,
    pub status: Status,
    pub started: i64,
    pub duration: f32,
    pub speakers: usize,
    pub summarized: bool,
    /// Matching text when searching.
    pub snippet: Option<String>,
}

struct Item {
    dir: PathBuf,
    m: Meeting,
}

pub struct Store {
    root: Mutex<PathBuf>,
    items: Mutex<HashMap<String, Item>>,
}

impl Store {
    pub fn open(root: &Path) -> Result<Self> {
        let s = Self { root: Mutex::new(root.into()), items: Mutex::default() };
        s.set_root(root)?;
        Ok(s)
    }

    pub fn root(&self) -> PathBuf {
        self.root.lock().clone()
    }

    pub fn set_root(&self, root: &Path) -> Result<()> {
        fs::create_dir_all(root).with_context(|| root.display().to_string())?;
        let mut items = HashMap::new();
        for e in fs::read_dir(root)?.flatten() {
            let dir = e.path();
            let Ok(text) = fs::read(dir.join("data/session.json")) else { continue };
            match serde_json::from_slice::<Meeting>(&text) {
                Ok(m) => {
                    items.insert(m.id.clone(), Item { dir, m });
                }
                Err(e) => log::warn!("{}: {e}", dir.display()),
            }
        }
        *self.root.lock() = root.into();
        *self.items.lock() = items;
        Ok(())
    }

    pub fn create(&self, m: Meeting) -> Result<PathBuf> {
        let dir = free_dir(&self.root(), &folder_name(&m), None);
        fs::create_dir_all(dir.join("data"))?;
        save(&dir, &m)?;
        self.items.lock().insert(m.id.clone(), Item { dir: dir.clone(), m });
        Ok(dir)
    }

    pub fn get(&self, id: &str) -> Option<Meeting> {
        self.items.lock().get(id).map(|i| i.m.clone())
    }

    /// Looks at a recording without copying it.
    pub fn read<T>(&self, id: &str, f: impl FnOnce(&Meeting) -> T) -> Option<T> {
        self.items.lock().get(id).map(|i| f(&i.m))
    }

    pub fn dir(&self, id: &str) -> Option<PathBuf> {
        self.items.lock().get(id).map(|i| i.dir.clone())
    }

    /// Changes a recording and saves it.
    pub fn update(&self, id: &str, f: impl FnOnce(&mut Meeting)) -> Result<Meeting> {
        let mut items = self.items.lock();
        let i = items.get_mut(id).context("recording not found")?;
        f(&mut i.m);
        save(&i.dir, &i.m)?;
        Ok(i.m.clone())
    }

    /// Changes it in memory only (the journal already has it on disk).
    pub fn update_live(&self, id: &str, f: impl FnOnce(&mut Meeting)) {
        if let Some(i) = self.items.lock().get_mut(id) {
            f(&mut i.m);
        }
    }

    /// Makes the folder name follow the title. Best effort: a file may be open in another program.
    pub fn rename_folder(&self, id: &str) {
        let root = self.root();
        let mut items = self.items.lock();
        let Some(i) = items.get_mut(id) else { return };
        let to = free_dir(&root, &folder_name(&i.m), Some(&i.dir));
        if to != i.dir && fs::rename(&i.dir, &to).is_ok() {
            i.dir = to;
        }
    }

    pub fn trash(&self, id: &str) -> Result<()> {
        let dir = self.dir(id).context("recording not found")?;
        #[cfg(not(target_os = "android"))]
        {
            // the player lets go of the audio a moment after it is closed
            use std::time::{Duration, Instant};
            let began = Instant::now();
            while let Err(e) = trash::delete(&dir) {
                if began.elapsed() > Duration::from_secs(4) {
                    log::error!("trash: {e}");
                    anyhow::bail!("a file of the recording is in use");
                }
                std::thread::sleep(Duration::from_millis(200));
            }
        }
        // there is no trash for an app's own files
        #[cfg(target_os = "android")]
        fs::remove_dir_all(&dir)?;
        self.items.lock().remove(id);
        Ok(())
    }

    /// Deletes a recording for good. Only for one that never was finished and whose source still exists.
    pub fn remove(&self, id: &str) -> Result<()> {
        let dir = self.dir(id).context("recording not found")?;
        fs::remove_dir_all(&dir)?;
        self.items.lock().remove(id);
        Ok(())
    }

    pub fn list(&self, query: &str) -> Vec<Entry> {
        let q = fold(query.trim());
        let mut v: Vec<Entry> = self
            .items
            .lock()
            .values()
            .filter_map(|i| {
                let m = &i.m;
                let mut snippet = None;
                if !q.is_empty() {
                    snippet = m
                        .segments
                        .iter()
                        .flat_map(|s| [Some(&s.text), s.translation.as_ref()])
                        .flatten()
                        .chain(m.summary.as_ref())
                        .find_map(|t| excerpt(t, &q));
                    let title = fold(&m.title);
                    if snippet.is_none() && !q.split_whitespace().all(|w| title.contains(w)) {
                        return None;
                    }
                }
                Some(Entry {
                    id: m.id.clone(),
                    title: m.title.clone(),
                    kind: m.kind,
                    status: m.status,
                    started: m.started,
                    duration: m.duration,
                    speakers: m.speakers.len(),
                    summarized: m.summary.is_some(),
                    snippet,
                })
            })
            .collect();
        v.sort_by_key(|e| std::cmp::Reverse(e.started));
        v
    }

    /// Recordings cut off by a crash or shutdown.
    pub fn unfinished(&self) -> Vec<String> {
        self.items.lock().values().filter(|i| i.m.status != Status::Ready).map(|i| i.m.id.clone()).collect()
    }
}

fn save(dir: &Path, m: &Meeting) -> Result<()> {
    let path = dir.join("data/session.json");
    let tmp = dir.join("data/session.json.tmp");
    fs::create_dir_all(dir.join("data"))?;
    let mut f = fs::File::create(&tmp)?;
    f.write_all(&serde_json::to_vec(m)?)?;
    f.sync_all()?;
    fs::rename(&tmp, &path)?;
    Ok(())
}

fn folder_name(m: &Meeting) -> String {
    let t = chrono::DateTime::from_timestamp_millis(m.started).unwrap_or_default().with_timezone(&chrono::Local);
    let clean: String =
        m.title.chars().map(|c| if c.is_control() || "<>:\"/\\|?*".contains(c) { ' ' } else { c }).collect();
    let clean: String = clean.split_whitespace().collect::<Vec<_>>().join(" ").chars().take(80).collect();
    format!("{} {}", t.format("%Y-%m-%d %H.%M"), clean).trim_end_matches(['.', ' ']).to_string()
}

fn free_dir(root: &Path, name: &str, current: Option<&Path>) -> PathBuf {
    (1..)
        .map(|n| root.join(if n == 1 { name.to_string() } else { format!("{name} ({n})") }))
        .find(|p| Some(p.as_path()) == current || !p.exists())
        .unwrap()
}

/// Lowercase without Vietnamese diacritics, one char per char, so that "hop" finds "họp".
pub fn fold(s: &str) -> String {
    s.chars().map(fold_char).collect()
}

fn fold_char(c: char) -> char {
    let c = c.to_lowercase().next().unwrap_or(c);
    match c {
        'à' | 'á' | 'ả' | 'ã' | 'ạ' | 'ă' | 'ằ' | 'ắ' | 'ẳ' | 'ẵ' | 'ặ' | 'â' | 'ầ' | 'ấ' | 'ẩ' | 'ẫ' | 'ậ' => 'a',
        'è' | 'é' | 'ẻ' | 'ẽ' | 'ẹ' | 'ê' | 'ề' | 'ế' | 'ể' | 'ễ' | 'ệ' => 'e',
        'ì' | 'í' | 'ỉ' | 'ĩ' | 'ị' => 'i',
        'ò' | 'ó' | 'ỏ' | 'õ' | 'ọ' | 'ô' | 'ồ' | 'ố' | 'ổ' | 'ỗ' | 'ộ' | 'ơ' | 'ờ' | 'ớ' | 'ở' | 'ỡ' | 'ợ' => 'o',
        'ù' | 'ú' | 'ủ' | 'ũ' | 'ụ' | 'ư' | 'ừ' | 'ứ' | 'ử' | 'ữ' | 'ự' => 'u',
        'ỳ' | 'ý' | 'ỷ' | 'ỹ' | 'ỵ' => 'y',
        'đ' => 'd',
        c => c,
    }
}

fn excerpt(text: &str, q: &str) -> Option<String> {
    let chars: Vec<char> = text.chars().collect();
    let folded: Vec<char> = chars.iter().map(|c| fold_char(*c)).collect();
    let q: Vec<char> = q.chars().collect();
    let at = folded.windows(q.len()).position(|w| w == q)?;
    let (a, b) = (at.saturating_sub(24), (at + q.len() + 48).min(chars.len()));
    let s: String = chars[a..b].iter().map(|c| if *c == '\n' { ' ' } else { *c }).collect();
    Some(format!("{}{}{}", if a > 0 { "…" } else { "" }, s.trim(), if b < chars.len() { "…" } else { "" }))
}

/// Segments as they were spoken, one JSON object per line.
pub struct Journal(fs::File);

impl Journal {
    pub const FILE: &str = "data/journal.jsonl";

    pub fn open(dir: &Path) -> Result<Self> {
        Ok(Self(fs::OpenOptions::new().create(true).append(true).open(dir.join(Self::FILE))?))
    }

    pub fn add(&mut self, s: &Segment) -> Result<()> {
        let mut line = serde_json::to_vec(s)?;
        line.push(b'\n');
        Ok(self.0.write_all(&line)?)
    }

    /// Last version of every segment, in time order.
    pub fn read(dir: &Path) -> Vec<Segment> {
        let text = fs::read_to_string(dir.join(Self::FILE)).unwrap_or_default();
        let mut by_id: HashMap<u32, Segment> = HashMap::new();
        for s in text.lines().filter_map(|l| serde_json::from_str::<Segment>(l).ok()) {
            by_id.insert(s.id, s);
        }
        let mut v: Vec<Segment> = by_id.into_values().collect();
        v.sort_by(|a, b| a.start.total_cmp(&b.start));
        v
    }
}

impl Meeting {
    /// Takes over what the journal has, keeping translations, which it does not.
    pub fn recover(&mut self, journal: Vec<Segment>) {
        for mut j in journal {
            match self.segments.iter_mut().find(|s| s.id == j.id) {
                Some(s) => {
                    j.translation = j.translation.or(s.translation.take());
                    *s = j;
                }
                None => self.segments.push(j),
            }
        }
        self.segments.sort_by(|a, b| a.start.total_cmp(&b.start));
    }
}

impl Segment {
    pub fn from_words(id: u32, track: usize, lang: Lang, speaker: Option<String>, words: Vec<Word>) -> Self {
        Self {
            id,
            track,
            start: words.first().map_or(0.0, |w| w.start),
            end: words.last().map_or(0.0, |w| w.end),
            lang,
            speaker,
            text: join_words(&words),
            words,
            translation: None,
        }
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    pub fn sample(title: &str) -> Meeting {
        let w = |t: &str, s: f32| Word { text: t.into(), start: s, end: s + 0.4 };
        let mut a =
            Segment::from_words(1, 0, Lang::Vi, Some("0-0".into()), vec![w("Chào", 0.0), w("cả", 0.5), w("nhà.", 1.0)]);
        a.translation = Some("Hello everyone.".into());
        let b = Segment::from_words(2, 1, Lang::En, Some("1-0".into()), vec![w("Good", 65.0), w("morning.", 65.5)]);
        Meeting {
            id: format!("t-{title}"),
            title: title.into(),
            untitled: false,
            kind: Kind::Meeting,
            status: Status::Ready,
            started: 1_798_600_000_000,
            duration: 66.0,
            lang: None,
            sources: vec![],
            off: vec![],
            target: None,
            terms: vec![],
            speakers: vec![
                Speaker { key: "0-0".into(), name: None },
                Speaker { key: "1-0".into(), name: None },
            ],
            segments: vec![a, b],
            peaks: vec![],
            summary: None,
            template: None,
            problem: None,
        }
    }

    pub fn temp(name: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("tiny-parley-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&d);
        d
    }

    #[test]
    fn saves_reloads_searches_and_renames() {
        let root = temp("store");
        let s = Store::open(&root).unwrap();
        s.create(sample("Họp: tuần/52?")).unwrap();
        let s = Store::open(&root).unwrap();
        let id = "t-Họp: tuần/52?";
        assert!(s.dir(id).unwrap().ends_with(s.dir(id).unwrap().file_name().unwrap()));
        assert!(s.dir(id).unwrap().to_string_lossy().ends_with("Họp tuần 52"));
        assert_eq!(s.list("hop tuan").len(), 1);
        assert_eq!(s.list("ca nha")[0].snippet.as_deref(), Some("Chào cả nhà."));
        assert_eq!(s.list("khong co").len(), 0);
        s.update(id, |m| m.title = "Tên mới".into()).unwrap();
        s.rename_folder(id);
        assert!(s.dir(id).unwrap().join("data/session.json").exists());
        assert!(s.dir(id).unwrap().to_string_lossy().ends_with("Tên mới"));
        // same title and time: a second folder, not a clash
        let mut two = sample("Tên mới");
        two.id = "other".into();
        assert!(s.create(two).unwrap().to_string_lossy().ends_with("(2)"));
        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn journal_keeps_the_last_version_and_survives_a_torn_line() {
        let dir = temp("journal");
        fs::create_dir_all(dir.join("data")).unwrap();
        let m = sample("x");
        let mut j = Journal::open(&dir).unwrap();
        j.add(&m.segments[1]).unwrap();
        j.add(&m.segments[0]).unwrap();
        let mut again = m.segments[0].clone();
        again.speaker = Some("0-7".into());
        j.add(&again).unwrap();
        j.0.write_all(b"{\"id\":9,\"tra").unwrap();
        let v = Journal::read(&dir);
        assert_eq!(v.len(), 2);
        assert_eq!(v[0].speaker.as_deref(), Some("0-7"));
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn a_save_in_the_middle_does_not_hide_the_journal() {
        let full = sample("x").segments;
        let mut m = sample("x");
        // saved early, when only the first one was there
        m.segments.truncate(1);
        m.segments[0].translation = Some("kept".into());
        m.segments[0].speaker = None;
        let mut journal = full.clone();
        journal[0].translation = None;
        m.recover(journal);
        assert_eq!(m.segments.iter().map(|s| s.id).collect::<Vec<_>>(), full.iter().map(|s| s.id).collect::<Vec<_>>());
        assert_eq!(m.segments[0].translation.as_deref(), Some("kept"));
        assert_eq!(m.segments[0].speaker, full[0].speaker);
    }

    #[test]
    fn translates_to_the_chosen_language_only() {
        let mut m = sample("x");
        assert_eq!((m.translate_to(Lang::Vi), m.translate_to(Lang::En)), (Some(Lang::En), Some(Lang::Vi)));
        m.target = Some(Lang::En);
        assert_eq!((m.translate_to(Lang::Vi), m.translate_to(Lang::En)), (Some(Lang::En), None));
    }

    #[test]
    fn names_speakers() {
        let m = sample("x");
        assert_eq!(m.speaker_name(Some("0-0"), Lang::Vi), "Người nói 1");
        assert_eq!(m.speaker_name(Some("1-0"), Lang::Vi), "Người nói 2");
        assert_eq!(m.speaker_name(None, Lang::En), "Unknown");
    }
}
