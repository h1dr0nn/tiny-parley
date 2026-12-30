//! Records WAV files in real time through the whole engine and prints what the app would show.
//!   sim <models> <llama> <gguf> <out> <meeting|translate> <mic.wav|-> [remote.wav]
use engine::{asr::Lang, audio::Source, llm::{Llm, Provider}, recorder::*, store::Kind};
use std::{sync::Arc, time::Duration};

fn main() {
    env_logger::init();
    let a: Vec<String> = std::env::args().collect();
    let (done_tx, done) = crossbeam_channel::unbounded();
    let emit: Emit = Arc::new(move |_, e| match e {
        Event::Level { .. } => {}
        Event::Ready | Event::Failed { .. } | Event::Summary { .. } => {
            println!("{e:?}");
            let _ = done_tx.send(());
        }
        Event::Segment { mut segment } => {
            segment.words.clear();
            println!("SEG {} [{:.1}-{:.1}] {:?} {:?}: {}", segment.id, segment.start, segment.end, segment.lang, segment.speaker, segment.text);
        }
        e => println!("    {}", format!("{e:?}").chars().take(220).collect::<String>()),
    });
    let file = |p: &str| ModelFile { path: p.into(), sha256: String::new() };
    let paths = Paths { models: a[1].clone().into(), llama: a[2].clone().into(), translation_model: file(&a[3]), summary_model: file(&std::env::var("SUMMARY").unwrap_or_default()) };
    let e = Engine::new(a[4].as_ref(), paths, Lang::Vi, emit).unwrap();
    let mut sources = vec![];
    let mut secs = 0f32;
    for (i, f) in a[6..].iter().enumerate().filter(|x| x.1 != "-") {
        let n = hound::WavReader::open(f).unwrap().duration() as f32 / 16000.0;
        secs = secs.max(n);
        sources.push(Source::File { path: f.clone(), mic: i == 0 });
    }
    let kind = if a[5] == "translate" { Kind::Translate } else { Kind::Meeting };
    let m = e.start(Start { kind, title: String::new(), lang: None, sources, target: None, terms: vec![] }).unwrap();
    std::thread::sleep(Duration::from_secs_f32(secs + 1.5));
    println!("--- stop");
    let t = std::time::Instant::now();
    e.stop(&m.id);
    done.recv_timeout(Duration::from_secs(300)).unwrap();
    println!("--- finished in {:.1}s", t.elapsed().as_secs_f32());
    // SUMMARY=<gguf> or CLAUDE=<model>
    let llm = |provider, model: String| Llm { provider, model, base_url: String::new(), key: String::new() };
    let llm = match std::env::var("CLAUDE") {
        Ok(m) => Some(llm(Provider::ClaudeCode, m)),
        _ => std::env::var("SUMMARY").ok().map(|_| llm(Provider::Local, String::new())),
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
}
