//! Recording through `AudioRecord`: a microphone, or what other apps play and allow to be recorded.

use super::{App, CaptureEvent, Device, HI, Packet, Source};
use crate::android::{call, read, tell};
use anyhow::{Context, Result, bail};
use crossbeam_channel::Sender;
use std::{
    sync::atomic::{AtomicBool, Ordering},
    time::{Duration, Instant},
};

/// Microphones besides the one the system picks; empty when there is no choice.
pub fn microphones() -> Result<Vec<Device>> {
    let list = call("mics", &[])?.unwrap_or_default();
    Ok(list
        .lines()
        .filter_map(|l| l.split_once('\t'))
        .map(|(id, name)| Device { id: id.into(), name: name.into(), default: false })
        .collect())
}

/// Android does not let an app choose another one to record.
pub fn apps() -> Result<Vec<App>> {
    Ok(vec![])
}

pub fn capture(
    track: usize,
    source: &Source,
    tx: &Sender<CaptureEvent>,
    stop: &AtomicBool,
    opened: impl FnOnce(),
) -> Result<()> {
    let args = match source {
        Source::Mic { device } => ["mic", device.as_deref().unwrap_or("")],
        Source::System => ["system", ""],
        Source::App { .. } => bail!("single apps cannot be recorded on this system"),
        Source::Import { .. } => bail!("a file is not a device"),
        #[cfg(feature = "sim")]
        Source::File { .. } => unreachable!(),
    };
    let id: i32 = call("open", &args)?.context("no recorder")?.parse()?;
    let _close = Close(id);
    opened();

    let mut buf = vec![0f32; HI / 10];
    let mut heard = Instant::now();
    let mut checked = Instant::now();
    let mut silenced = false;
    while !stop.load(Ordering::Relaxed) {
        let n = read(id, &mut buf)?;
        if n > 0 {
            heard = Instant::now();
            let samples = buf[..n].to_vec();
            if tx.send(CaptureEvent::Audio(Packet { track, samples, at: heard })).is_err() {
                return Ok(());
            }
        } else {
            if heard.elapsed() > Duration::from_secs(3) {
                bail!("the audio device stopped");
            }
            std::thread::sleep(Duration::from_millis(10));
        }
        // a phone call, or another app that takes the microphone, leaves only silence for this one
        if checked.elapsed() > Duration::from_secs(1) {
            checked = Instant::now();
            let now = call("silenced", &[&id.to_string()])?.is_some();
            if now != silenced {
                silenced = now;
                let _ = tx.send(match now {
                    true => CaptureEvent::Lost { track, reason: "another app is using the microphone".into() },
                    false => CaptureEvent::Restored { track },
                });
            }
        }
    }
    Ok(())
}

struct Close(i32);

impl Drop for Close {
    fn drop(&mut self) {
        tell("close", &[&self.0.to_string()]);
    }
}
