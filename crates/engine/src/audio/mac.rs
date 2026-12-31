use super::{App, CaptureEvent, Device, HI, Packet, Source};
use anyhow::{Result, anyhow, bail};
use cpal::{
    BufferSize, SampleFormat, StreamConfig,
    traits::{DeviceTrait, HostTrait, StreamTrait},
};
use crossbeam_channel::Sender;
use std::{
    sync::atomic::{AtomicBool, Ordering},
    time::{Duration, Instant},
};

pub fn microphones() -> Result<Vec<Device>> {
    let host = cpal::default_host();
    let default = host.default_input_device().and_then(|d| d.id().ok()).map(|i| i.to_string());
    let mut out = vec![];
    for d in host.input_devices()? {
        let id = d.id()?.to_string();
        out.push(Device { name: d.description()?.name().to_string(), default: Some(&id) == default.as_ref(), id });
    }
    Ok(out)
}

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
    let host = cpal::default_host();
    let (device, config) = match source {
        Source::Mic { device } => {
            let d = match device {
                Some(id) => host.input_devices()?.find(|d| d.id().is_ok_and(|i| i.to_string() == *id)),
                None => host.default_input_device(),
            }
            .ok_or_else(|| anyhow!("microphone not found"))?;
            let c = d.default_input_config()?;
            (d, c)
        }
        // an input stream on an output device records what it plays (Core Audio process tap, macOS 14.6+)
        Source::System => {
            let d = host.default_output_device().ok_or_else(|| anyhow!("no output device"))?;
            let c = d.default_output_config()?;
            (d, c)
        }
        Source::App { .. } => bail!("recording a single application is not supported on macOS yet"),
        Source::Import { .. } => bail!("a file is not a device"),
        #[cfg(feature = "sim")]
        Source::File { .. } => unreachable!(),
    };
    if config.sample_format() != SampleFormat::F32 {
        bail!("unsupported sample format {}", config.sample_format());
    }
    let ch = config.channels() as usize;
    let rate = config.sample_rate();
    let mut resample = Linear::new(rate as f64 / HI as f64);
    let (etx, erx) = crossbeam_channel::bounded(4);
    let tx = tx.clone();
    let stream = device.build_input_stream(
        StreamConfig { channels: config.channels(), sample_rate: rate, buffer_size: BufferSize::Default },
        move |data: &[f32], _: &_| {
            let mono = data.chunks_exact(ch).map(|f| f.iter().sum::<f32>() / ch as f32);
            let samples = resample.run(mono);
            let _ = tx.send(CaptureEvent::Audio(Packet { track, samples, at: Instant::now() }));
        },
        move |e| {
            let _ = etx.try_send(e.to_string());
        },
        None,
    )?;
    stream.play()?;
    opened();
    while !stop.load(Ordering::Relaxed) {
        if let Ok(e) = erx.recv_timeout(Duration::from_millis(200)) {
            bail!("{e}");
        }
    }
    Ok(())
}

/// Linear interpolation to 48 kHz. Speech sources are 44.1 or 48 kHz (or lower for headsets), so its high-frequency
/// error stays above the range recognition uses.
struct Linear {
    step: f64,
    pos: f64,
    last: f32,
}

impl Linear {
    fn new(step: f64) -> Self {
        Self { step, pos: 0.0, last: 0.0 }
    }
    fn run(&mut self, x: impl Iterator<Item = f32>) -> Vec<f32> {
        let mut out = vec![];
        for v in x {
            while self.pos < 1.0 {
                out.push(self.last + (v - self.last) * self.pos as f32);
                self.pos += self.step;
            }
            self.pos -= 1.0;
            self.last = v;
        }
        out
    }
}
