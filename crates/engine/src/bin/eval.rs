//! Accuracy checks on labelled audio.
//!   eval asr <models> <list.tsv> <vi|en> <count>
//!   eval summary <llama> <gguf | claude:model> <vi|en> <transcript.txt>
//!   eval long <models> <vi|en|auto> <file.wav>...   (what was said in file.txt, else the text is printed)
//!   eval diar <models> <file.wav>...      (labels in file.txt: start end speaker)
use engine::{SR, asr::*, diar::*};
use std::{collections::HashMap, path::Path, time::Instant};

fn wav(p: &str) -> Vec<f32> {
    let mut r = hound::WavReader::open(p).unwrap();
    assert_eq!(r.spec().sample_rate as usize, SR);
    r.samples::<i16>().map(|s| s.unwrap() as f32 / 32768.0).collect()
}

fn labels(f: &str) -> Vec<(f32, f32, String)> {
    std::fs::read_to_string(f.replace(".wav", ".txt"))
        .unwrap()
        .lines()
        .map(|l| {
            let v: Vec<&str> = l.split(' ').collect();
            (v[0].parse().unwrap(), v[1].parse().unwrap(), v[2].into())
        })
        .collect()
}

fn norm(s: &str) -> Vec<String> {
    s.to_lowercase()
        .chars()
        .map(|c| if c.is_alphanumeric() || c == '\'' { c } else { ' ' })
        .collect::<String>()
        .split_whitespace()
        .map(String::from)
        .collect()
}

fn edits(a: &[String], b: &[String]) -> usize {
    let mut row: Vec<usize> = (0..=b.len()).collect();
    for (i, x) in a.iter().enumerate() {
        let mut diag = row[0];
        row[0] = i + 1;
        for (j, y) in b.iter().enumerate() {
            let v = (diag + (x != y) as usize).min(row[j] + 1).min(row[j + 1] + 1);
            diag = std::mem::replace(&mut row[j + 1], v);
        }
    }
    row[b.len()]
}

fn live(m: &AsrModels, choice: LangChoice, a: &[f32], low_cpu: bool) -> (Vec<Utterance>, usize) {
    let mut t = LiveTrack::new(m, choice, vec![]);
    t.low_cpu = low_cpu;
    let (mut ev, mut out, mut partials) = (vec![], vec![], 0);
    for c in a.chunks(1600) {
        t.push(c, &mut ev);
    }
    t.finish(&mut ev);
    for e in ev {
        match e {
            AsrEvent::Final(u) => out.push(u),
            AsrEvent::Partial { .. } => partials += 1,
            AsrEvent::Dropped => {}
        }
    }
    (out, partials)
}

fn asr(m: &AsrModels, list: &str, lang: Lang, count: usize) {
    let text = std::fs::read_to_string(list).unwrap();
    let mut e = [0usize; 3];
    let (mut n, mut secs, mut time, mut wrong, mut utts) = (0, 0.0, [0.0; 3], 0, 0);
    for line in text.lines().take(count) {
        let f: Vec<&str> = line.split('\t').collect();
        let a = wav(f[0]);
        secs += a.len() as f64 / SR as f64;
        let want = norm(f[1]);
        n += want.len();
        let t = Instant::now();
        let file = m.transcribe(&a, lang, &[]);
        time[0] += t.elapsed().as_secs_f64();
        e[0] += edits(&want, &norm(&join_words(&file)));
        for (k, choice) in [(1, Some(lang)), (2, None)] {
            let t = Instant::now();
            let (u, _) = live(m, choice, &a, false);
            time[k] += t.elapsed().as_secs_f64();
            let got = u.iter().map(|u| join_words(&u.words)).collect::<Vec<_>>().join(" ");
            let d = edits(&want, &norm(&got));
            e[k] += d;
            if k == 2 {
                utts += u.len();
                wrong += u.iter().filter(|u| u.lang != lang).count();
                if d * 5 > want.len() {
                    println!("  want {}\n  got  {got}", f[1]);
                }
            }
        }
    }
    for (k, name) in ["file", "live fixed", "live auto"].iter().enumerate() {
        println!("{name}: WER {:.1}%  speed {:.0}x", 100.0 * e[k] as f64 / n as f64, secs / time[k]);
    }
    println!("{secs:.0}s audio, {utts} utterances, {wrong} in the wrong language");
}

/// Whole recordings, as they come out of the app: live, and read again afterwards. GAIN in dB is applied first.
fn long(m: &AsrModels, choice: LangChoice, files: &[String]) {
    let gain = 10f32.powf(std::env::var("GAIN").map_or(0.0, |g| g.parse().unwrap()) / 20.0);
    for f in files {
        let a: Vec<f32> = wav(f).iter().map(|x| (x * gain).clamp(-1.0, 1.0)).collect();
        let live = live(m, choice, &a, false).0;
        let text = live.iter().map(|u| join_words(&u.words)).collect::<Vec<_>>();
        let heard: Vec<_> = live.iter().map(|u| (u.start, u.end, u.lang)).collect();
        let again = m.reread(&a, stretches(&heard, a.len() as f32 / SR as f32), choice.is_none(), &[], &|| false, &mut |_, _| {}).unwrap();
        let file = again.iter().map(|(l, w)| format!("{} {}", if choice.is_none() { l.code() } else { "" }, join_words(w))).collect::<Vec<_>>().join("\n");
        let name = f.rsplit('/').next().unwrap();
        match std::fs::read_to_string(f.replace(".wav", ".txt")).or_else(|_| std::fs::read_to_string(f.split('_').next().unwrap().to_owned() + ".txt")) {
            Ok(want) => {
                let want = norm(&want);
                let wer = |got: &str| 100.0 * edits(&want, &norm(got)) as f64 / want.len() as f64;
                let cut = text.iter().filter(|t| !t.ends_with(['.', '?', '!'])).count();
                println!("{name}: live {:.1}% ({} utterances, {cut} cut) | again {:.1}% ({})", wer(&text.join(" ")), text.len(), wer(&file), again.len());
            }
            _ => println!("== {name}\n-- live\n{}\n-- again\n{file}", text.join("\n")),
        }
    }
}

/// Diarization error rate on 10 ms frames without overlap handling subtleties, best greedy speaker mapping.
fn der(want: &[(f32, f32, String)], got: &[Turn]) -> f32 {
    let end = want.iter().map(|w| w.1).fold(0.0, f32::max);
    let n = (end * 100.0) as usize + 1;
    let mut names: Vec<&str> = want.iter().map(|w| w.2.as_str()).collect();
    names.sort();
    names.dedup();
    let mut r = vec![0u64; n];
    let mut h = vec![0u64; n];
    for (s, e, p) in want {
        let k = names.iter().position(|x| x == p).unwrap();
        r[(s * 100.0) as usize..((e * 100.0) as usize).min(n)].iter_mut().for_each(|f| *f |= 1 << k);
    }
    for t in got {
        let (a, b) = (((t.start * 100.0) as usize).min(n), ((t.end * 100.0) as usize).min(n));
        h[a..b].iter_mut().for_each(|f| *f |= 1 << t.speaker.min(63));
    }
    let mut c: HashMap<(usize, usize), usize> = HashMap::new();
    for (x, y) in r.iter().zip(&h) {
        for i in 0..names.len() {
            for j in 0..64 {
                if x >> i & 1 == 1 && y >> j & 1 == 1 {
                    *c.entry((i, j)).or_default() += 1;
                }
            }
        }
    }
    let mut pairs: Vec<_> = c.into_iter().collect();
    pairs.sort_by_key(|p| std::cmp::Reverse(p.1));
    let mut map: HashMap<usize, usize> = HashMap::new();
    for ((i, j), _) in pairs {
        if !map.contains_key(&j) && !map.values().any(|v| *v == i) {
            map.insert(j, i);
        }
    }
    let (mut err, mut total) = (0, 0);
    for (x, y) in r.iter().zip(&h) {
        let (nr, nh) = (x.count_ones(), y.count_ones());
        let ok = map.iter().filter(|(j, i)| y >> **j & 1 == 1 && x >> **i & 1 == 1).count() as u32;
        total += nr;
        err += nr.max(nh) - ok;
    }
    100.0 * err as f32 / total as f32
}

/// `eval summary <llama folder> <gguf, or claude:model> <vi|en> <transcript.txt>`: lines like "[00:08] Name: text".
fn summary(a: &[String]) {
    use engine::{llama::Server, llm::*, store::*, summary};
    use std::sync::atomic::AtomicBool;
    let lang = if a[2] == "vi" { Lang::Vi } else { Lang::En };
    let mut m = Meeting {
        id: String::new(),
        title: String::new(),
        untitled: true,
        kind: Kind::Meeting,
        status: Status::Ready,
        started: 1_798_600_000_000,
        duration: 0.0,
        lang: None,
        sources: vec![],
        off: vec![],
        target: None,
        terms: vec![],
        speakers: vec![],
        segments: vec![],
        peaks: vec![],
        summary: None,
        template: None,
        problem: None,
    };
    for (i, l) in std::fs::read_to_string(&a[3]).unwrap().lines().enumerate() {
        let (t, rest) = l[1..].split_once("] ").unwrap();
        let (who, text) = rest.split_once(": ").unwrap();
        let start = t.split(':').fold(0.0, |s, n| s * 60.0 + n.parse::<f32>().unwrap());
        if !m.speakers.iter().any(|s| s.key == who) {
            m.speakers.push(Speaker { key: who.into(), name: Some(who.into()) });
        }
        m.duration = start;
        m.segments.push(Segment {
            id: i as u32,
            track: 0,
            start,
            end: start + 3.0,
            lang,
            speaker: Some(who.into()),
            text: text.into(),
            words: vec![],
            translation: None,
        });
    }
    let no = AtomicBool::new(false);
    let t = Instant::now();
    let mut llm = Llm { provider: Provider::Local, model: "local".into(), base_url: String::new(), key: String::new() };
    let _server = if let Some(m) = a[1].strip_prefix("claude:") {
        llm.provider = Provider::ClaudeCode;
        llm.model = m.into();
        None
    } else {
        let s = Server::start(a[0].as_ref(), a[1].as_ref(), LOCAL_CONTEXT, 1, &no).unwrap();
        llm.base_url = format!("{}/v1", s.url);
        llm.key = s.key.clone();
        Some(s)
    };
    println!("ready in {:.1}s", t.elapsed().as_secs_f32());
    let q = summary::Request { template: "", lang, extra: "" };
    let (title, text) = summary::write(&llm, &m, &q, &no, &mut |_| {}).unwrap();
    println!("{:.1}s\n# {}\n\n{text}", t.elapsed().as_secs_f32(), title.unwrap_or_default());
}

fn main() {
    let a: Vec<String> = std::env::args().collect();
    if a[1] == "summary" {
        return summary(&a[2..]);
    }
    let models = Path::new(&a[2]);
    let m = AsrModels::load(models).unwrap();
    let spk = models.join("speakrs");
    match a[1].as_str() {
        "asr" => asr(&m, &a[3], if a[4] == "vi" { Lang::Vi } else { Lang::En }, a[5].parse().unwrap()),
        "long" => long(&m, match a[3].as_str() { "vi" => Some(Lang::Vi), "en" => Some(Lang::En), _ => None }, &a[4..]),
        "diar" => {
            for f in &a[3..] {
                let audio = wav(f);
                let want = labels(f);
                let mode = if std::env::var("CPU").is_ok() { speakrs::ExecutionMode::Cpu } else { FAST };
                let mut d = Diarizer::open_on(&spk, mode).unwrap();
                let t = Instant::now();
                let full = d.run(&audio).unwrap();
                let speed = audio.len() as f64 / SR as f64 / t.elapsed().as_secs_f64();
                let mut on = OnlineSpeakers::open(&spk, d.fast).unwrap();
                let (u, _) = live(&m, Some(Lang::En), &audio, true);
                let t = Instant::now();
                let online: Vec<Turn> = u
                    .iter()
                    .filter_map(|u| {
                        on.assign(0, u.start, u.end, &u.audio).map(|speaker| Turn { start: u.start, end: u.end, speaker })
                    })
                    .collect();
                let count = |t: &[Turn]| t.iter().map(|t| t.speaker).collect::<std::collections::HashSet<_>>().len();
                let mut names: Vec<_> = want.iter().map(|w| &w.2).collect();
                names.sort();
                names.dedup();
                println!(
                    "{f}: speakers {} | full DER {:.1}% ({}) {speed:.0}x | live DER {:.1}% ({}) {:.0} ms/utt",
                    names.len(),
                    der(&want, &full),
                    count(&full),
                    der(&want, &online),
                    count(&online),
                    t.elapsed().as_millis() as f64 / u.len().max(1) as f64
                );
            }
        }
        // what each model makes of every live utterance
        "both" => {
            for f in &a[3..] {
                let mut t = LiveTrack::new(&m, None, vec![]);
                let mut out = vec![];
                wav(f).chunks(1600).for_each(|c| t.push(c, &mut out));
                t.finish(&mut out);
                for e in out {
                    let AsrEvent::Final(u) = e else { continue };
                    println!("[{:.1}] {:?} heard {:?}", u.start, u.lang, m.detect(&u.audio));
                    println!("   live {}", join_words(&u.words));
                    for l in [Lang::Vi, Lang::En] {
                        println!("   {} {}", l.code(), join_words(&m.transcribe(&u.audio, l, &[])));
                    }
                }
            }
        }
        _ => panic!("asr | long | diar | both"),
    }
}
