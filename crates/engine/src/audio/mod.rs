//! Capture, alignment, echo removal and archive files.
#[cfg(target_os = "android")]
mod android;
pub mod archive;
pub mod import;
#[cfg(target_os = "macos")]
mod mac;
pub mod mixer;
#[cfg(windows)]
mod win;

use crossbeam_channel::Sender;
use serde::{Deserialize, Serialize};
use std::{
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
    thread::JoinHandle,
    time::{Duration, Instant},
};

/// Capture and archive rate.
pub const HI: usize = 48_000;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "lowercase")]
pub enum Source {
    /// A microphone; None follows the system default.
    Mic { device: Option<String> },
    /// Everything the computer plays, except this app.
    System,
    /// One application and its child processes.
    App { pid: u32, name: String },
    /// An audio or video file that was added instead of recorded, and those that go on after it. Read once, then not
    /// needed any more.
    Import {
        path: std::path::PathBuf,
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        more: Vec<std::path::PathBuf>,
    },
    /// Plays a 16 kHz WAV file in real time, for automated runs.
    #[cfg(feature = "sim")]
    File { path: String, mic: bool },
}

impl Source {
    pub fn is_mic(&self) -> bool {
        #[cfg(feature = "sim")]
        if let Source::File { mic, .. } = self {
            return *mic;
        }
        matches!(self, Source::Mic { .. })
    }
}

#[derive(Clone, Debug, Serialize)]
pub struct Device {
    pub id: String,
    pub name: String,
    pub default: bool,
}

#[derive(Clone, Debug, Serialize)]
pub struct App {
    pub pid: u32,
    pub name: String,
    /// Playing sound right now.
    pub active: bool,
}

/// Mono 48 kHz samples, stamped when they arrived.
pub struct Packet {
    pub track: usize,
    pub samples: Vec<f32>,
    pub at: Instant,
}

pub enum CaptureEvent {
    Audio(Packet),
    /// The source stopped working and is being reopened.
    Lost { track: usize, reason: String },
    Restored { track: usize },
}

#[cfg(target_os = "android")]
use android as os;
#[cfg(windows)]
use win as os;
#[cfg(target_os = "macos")]
use mac as os;

pub use os::{apps, microphones};

/// Whether single applications can be recorded on this system.
pub const PER_APP: bool = cfg!(windows);

/// Runs a source on its own thread until `stop` is set, reopening it if the device goes away. Fails if the source
/// cannot be opened the first time.
pub fn start(
    track: usize,
    source: Source,
    tx: Sender<CaptureEvent>,
    stop: Arc<AtomicBool>,
) -> anyhow::Result<JoinHandle<()>> {
    let (ready_tx, ready_rx) = crossbeam_channel::bounded(1);
    let handle = std::thread::Builder::new().name(format!("capture-{track}")).spawn(move || {
        let mut ready = Some(ready_tx);
        let mut lost = false;
        while !stop.load(Ordering::Relaxed) {
            let opened = |ready: &mut Option<Sender<Result<(), String>>>, lost: &mut bool| {
                if let Some(r) = ready.take() {
                    let _ = r.send(Ok(()));
                }
                if std::mem::take(lost) {
                    let _ = tx.send(CaptureEvent::Restored { track });
                }
            };
            #[cfg(feature = "sim")]
            if let Source::File { path, .. } = &source {
                opened(&mut ready, &mut lost);
                return play(track, path, &tx, &stop);
            }
            match os::capture(track, &source, &tx, &stop, || opened(&mut ready, &mut lost)) {
                Ok(()) => return,
                Err(e) => {
                    if let Some(r) = ready.take() {
                        let _ = r.send(Err(e.to_string()));
                        return;
                    }
                    if !lost {
                        lost = true;
                        let _ = tx.send(CaptureEvent::Lost { track, reason: e.to_string() });
                    }
                    std::thread::sleep(Duration::from_millis(700));
                }
            }
        }
    })?;
    match ready_rx.recv_timeout(Duration::from_secs(10)) {
        Ok(Ok(())) => Ok(handle),
        Ok(Err(e)) => Err(anyhow::anyhow!(e)),
        Err(_) => Err(anyhow::anyhow!("the audio device did not respond")),
    }
}

#[cfg(feature = "sim")]
fn play(track: usize, path: &str, tx: &Sender<CaptureEvent>, stop: &AtomicBool) {
    let audio = archive::read_wav(path.as_ref()).expect("simulation file");
    let began = Instant::now();
    for (i, c) in audio.chunks(160).enumerate() {
        let due = began + Duration::from_millis(10 * (i as u64 + 1));
        std::thread::sleep(due.saturating_duration_since(Instant::now()));
        if stop.load(Ordering::Relaxed) {
            return;
        }
        let samples = c.iter().flat_map(|v| [*v; 3]).collect();
        let _ = tx.send(CaptureEvent::Audio(Packet { track, samples, at: Instant::now() }));
    }
    while !stop.load(Ordering::Relaxed) {
        std::thread::sleep(Duration::from_millis(20));
    }
}
