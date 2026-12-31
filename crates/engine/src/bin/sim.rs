//! Records WAV files in real time through the whole engine and prints what the app would show.
//!   sim <models> <llama> <gguf> <out> <meeting|translate> <mic.wav|-> [remote.wav]
//! STEPS changes things on the way, each after so many seconds: "8 0=other.wav; 16 1=off; 20 to=en"
//! IMPORT=1 adds the files, of any audio or video kind, as one recording instead of recording them. CANCEL=2 gives that up after 2 seconds.
//! RESUME=1 records nothing and finishes what a crash left in <out>. TRASH=1 throws the recording away at the end.
use engine::{asr::Lang, audio::Source, llm::{Llm, Provider}, recorder::*, store::Kind};
use std::{sync::Arc, time::Duration};

fn main() {
    env_logger::init();
    let a: Vec<String> = std::env::args().collect();
    let (done_tx, done) = crossbeam_channel::unbounded();
    let emit: Emit = Arc::new(move |_, e| match e {
        Event::Level { .. } => {}
        Event::Ready | Event::Gone | Event::Failed { .. } | Event::Summary { .. } => {
            println!("{e:?}");
            let _ = done_tx.send(());
        }
        Event::Segment { mut segment } => {
            segment.words.clear();
            println!("SEG {} [{:.1}-{:.1}] {:?} {:?}: {}", segment.id, segment.start, segment.end, segment.lang, segment.speaker, segment.text);
        }
        e => println!("    {}", format!("{e:?}").chars().take(220).collect::<String>()),
    });
    let sha = std::env::var("SHA").unwrap_or_default();
    let file = |p: &str| ModelFile { path: p.into(), sha256: String::new() };
    let paths = Paths { models: a[1].clone().into(), llama: a[2].clone().into(), translation_model: ModelFile { sha256: sha, ..file(&a[3]) }, summary_models: vec![("local", file(&std::env::var("SUMMARY").unwrap_or_default()))] };
    let e = Engine::new(a[4].as_ref(), paths, Lang::Vi, emit).unwrap();
    if std::env::var("RESUME").is_ok() {
        let left = e.store.unfinished();
        println!("--- unfinished: {left:?}");
        e.resume_unfinished();
        for id in left {
            done.recv_timeout(Duration::from_secs(300)).unwrap();
            let m = e.store.get(&id).unwrap();
            println!("{:?} {:.1}s\n{}", m.status, m.duration, engine::export::transcript_text(&m, Lang::Vi));
        }
        return;
    }
    let kind = if a[5] == "translate" { Kind::Translate } else { Kind::Meeting };
    if std::env::var("IMPORT").is_ok() {
        let began = std::time::Instant::now();
        let add = Import { paths: a[6..].iter().map(Into::into).collect(), kind, title: String::new(), lang: None, target: None, terms: vec![] };
        let m = e.import(add).unwrap();
        if let Some(s) = std::env::var("CANCEL").ok().and_then(|s| s.parse().ok()) {
            std::thread::sleep(Duration::from_secs_f32(s));
            println!("--- cancel: {:?}", e.cancel_import(&m.id));
        }
        done.recv_timeout(Duration::from_secs(1800)).unwrap();
        let took = began.elapsed().as_secs_f32();
        let Some(m) = e.store.get(&m.id) else { return println!("--- gone, folders left: {}", std::fs::read_dir(&a[4]).unwrap().count()) };
        println!("# {} ({})\n{}", m.title, engine::export::when(&m, Lang::Vi), engine::export::transcript_text(&m, Lang::Vi));
        println!("--- {:.1}s of sound in {took:.1}s, problem {:?}", m.duration, m.problem);
        return;
    }
    let mut sources = vec![];
    let mut secs = 0f32;
    for (i, f) in a[6..].iter().enumerate().filter(|x| x.1 != "-") {
        let n = hound::WavReader::open(f).unwrap().duration() as f32 / 16000.0;
        secs = secs.max(n);
        sources.push(Source::File { path: f.clone(), mic: i == 0 });
    }
    let m = e.start(Start { kind, title: String::new(), lang: None, sources, target: None, terms: vec![] }).unwrap();
    let began = std::time::Instant::now();
    let wait = |s: f32| std::thread::sleep(Duration::from_secs_f32(s).saturating_sub(began.elapsed()));
    for step in std::env::var("STEPS").unwrap_or_default().split(';').map(str::trim).filter(|s| !s.is_empty()) {
        let (at, what) = step.split_once(' ').unwrap();
        let (key, value) = what.split_once('=').unwrap();
        wait(at.parse().unwrap());
        let r = if key == "to" {
            e.set_target(&m.id, match value { "en" => Some(Lang::En), "vi" => Some(Lang::Vi), _ => None })
        } else {
            let track: usize = key.parse().unwrap();
            e.set_source(&m.id, track, (value != "off").then(|| Source::File { path: value.into(), mic: track == 0 }))
        };
        println!("--- {step}: {r:?}");
    }
    wait(secs + 1.5);
    println!("--- stop");
    let t = std::time::Instant::now();
    e.stop(&m.id);
    done.recv_timeout(Duration::from_secs(300)).unwrap();
    println!("--- finished in {:.1}s", t.elapsed().as_secs_f32());
    // SUMMARY=<gguf> or CLAUDE=<model>
    let llm = |provider, model: String| Llm { provider, model, base_url: String::new(), key: String::new() };
    let llm = match std::env::var("CLAUDE") {
        Ok(m) => Some(llm(Provider::ClaudeCode, m)),
        _ => std::env::var("SUMMARY").ok().map(|_| llm(Provider::Local, "local".into())),
    };
    if let Some(llm) = llm {
        let t = std::time::Instant::now();
        e.summarize(&m.id, llm, Ask { template: String::new(), lang: None, extra: String::new() });
        done.recv_timeout(Duration::from_secs(300)).unwrap();
        println!("--- summary in {:.1}s", t.elapsed().as_secs_f32());
    }
    let m = e.store.get(&m.id).unwrap();
    println!("# {}\n{}\n", m.title, m.summary.as_deref().unwrap_or("-"));
    print!("{}", engine::export::transcript_text(&m, Lang::Vi));
    let dir = e.store.dir(&m.id).unwrap();
    for d in [dir.clone(), dir.join("data")] {
        for f in std::fs::read_dir(d).unwrap().flatten() {
            println!("{} {}", f.path().display(), f.metadata().unwrap().len());
        }
    }
    if std::env::var("TRASH").is_ok() {
        println!("--- trash: {:?}, folder left: {}", e.trash(&m.id), dir.exists());
    }
}
