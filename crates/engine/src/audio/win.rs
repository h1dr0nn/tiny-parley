use super::{App, CaptureEvent, Device, HI, Packet, Source};
use anyhow::{Context, Result, anyhow, bail};
use crossbeam_channel::Sender;
use std::{
    collections::BTreeMap,
    sync::atomic::{AtomicBool, Ordering},
    time::Instant,
};
use wasapi::{AudioClient, DeviceEnumerator, Direction, SampleType, SessionState, StreamMode, WaveFormat};
use windows::{
    Win32::{
        Foundation::CloseHandle,
        System::Threading::{
            OpenProcess, PROCESS_NAME_WIN32, PROCESS_QUERY_LIMITED_INFORMATION, QueryFullProcessImageNameW,
        },
    },
    core::PWSTR,
};

pub fn microphones() -> Result<Vec<Device>> {
    in_mta(|| {
        let e = DeviceEnumerator::new()?;
        let default = e.get_default_device(Direction::Capture).and_then(|d| d.get_id()).ok();
        let mut out = vec![];
        for d in &e.get_device_collection(Direction::Capture)? {
            let d = d?;
            let id = d.get_id()?;
            out.push(Device { name: d.get_friendlyname()?, default: Some(&id) == default.as_ref(), id });
        }
        Ok(out)
    })
}

/// Applications that have an audio session, playing ones first.
pub fn apps() -> Result<Vec<App>> {
    in_mta(|| {
        let e = DeviceEnumerator::new()?;
        let own = std::process::id();
        let mut found: BTreeMap<String, App> = BTreeMap::new();
        for d in &e.get_device_collection(Direction::Render)? {
            let Ok(m) = d.and_then(|d| d.get_iaudiosessionmanager()) else { continue };
            let Ok(sessions) = m.get_audiosessionenumerator() else { continue };
            for s in &sessions {
                let Ok(s) = s else { continue };
                let pid = s.get_process_id().unwrap_or(0);
                if pid == 0 || pid == own {
                    continue;
                }
                let Some(name) = process_name(pid) else { continue };
                let active = matches!(s.get_state(), Ok(SessionState::Active));
                let app = found.entry(name.clone()).or_insert(App { pid, name, active });
                if active && !app.active {
                    *app = App { pid, active, name: app.name.clone() };
                }
            }
        }
        let mut v: Vec<App> = found.into_values().collect();
        v.sort_by_key(|a| (!a.active, a.name.to_lowercase()));
        Ok(v)
    })
}

/// COM needs its own initialized thread: callers may live on a UI (STA) thread.
fn in_mta<T: Send>(f: impl FnOnce() -> Result<T> + Send) -> Result<T> {
    std::thread::scope(|s| {
        s.spawn(|| {
            windows_core::init_mta()?;
            f()
        })
        .join()
        .map_err(|_| anyhow!("audio device query failed"))?
    })
}

fn process_name(pid: u32) -> Option<String> {
    let mut buf = [0u16; 1024];
    let mut n = buf.len() as u32;
    // SAFETY: the handle is checked and closed; buf and n describe a valid buffer
    let ok = unsafe {
        let h = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid).ok()?;
        let ok = QueryFullProcessImageNameW(h, PROCESS_NAME_WIN32, PWSTR(buf.as_mut_ptr()), &mut n);
        let _ = CloseHandle(h);
        ok
    };
    ok.ok()?;
    let path = String::from_utf16_lossy(&buf[..n as usize]);
    let stem = std::path::Path::new(&path).file_stem()?.to_str()?.to_string();
    Some(match stem.to_lowercase().as_str() {
        "chrome" => "Google Chrome".into(),
        "msedge" => "Microsoft Edge".into(),
        "msedgewebview2" => "Edge WebView".into(),
        "firefox" => "Firefox".into(),
        "zoom" => "Zoom".into(),
        "ms-teams" | "teams" => "Microsoft Teams".into(),
        "slack" => "Slack".into(),
        "discord" => "Discord".into(),
        "telegram" => "Telegram".into(),
        "zalo" => "Zalo".into(),
        "vlc" => "VLC".into(),
        "spotify" => "Spotify".into(),
        "shellexperiencehost" | "explorer" => return None,
        _ => {
            let mut c = stem.chars();
            c.next()?.to_uppercase().chain(c).collect()
        }
    })
}

pub fn capture(
    track: usize,
    source: &Source,
    tx: &Sender<CaptureEvent>,
    stop: &AtomicBool,
    opened: impl FnOnce(),
) -> Result<()> {
    let _ = windows_core::init_mta();
    let format = WaveFormat::new(32, 32, SampleType::Float, HI, 2, None);
    let mode = StreamMode::EventsShared { autoconvert: true, buffer_duration_hns: 0 };
    let e = DeviceEnumerator::new()?;
    // a default microphone that changes mid-recording is followed by reopening it
    let mut follow = None;
    let mut client = match source {
        Source::Mic { device } => {
            let d = match device {
                Some(id) => e.get_device(id)?,
                None => e.get_default_device(Direction::Capture)?,
            };
            if device.is_none() {
                follow = Some(d.get_id()?);
            }
            d.get_iaudioclient()?
        }
        // everything except this process, on every output device
        Source::System => AudioClient::new_application_loopback_client(std::process::id(), false).join()?,
        Source::App { pid, .. } => AudioClient::new_application_loopback_client(*pid, true).join().context("the application is gone")?,
        Source::Import { .. } => bail!("a file is not a device"),
        #[cfg(feature = "sim")]
        Source::File { .. } => unreachable!(),
    };
    client.initialize_client(&format, Direction::Capture, mode, None)?;
    let event = client.set_get_eventhandle()?;
    let cap = client.get_audiocaptureclient()?;
    client.start_stream()?;
    opened();

    let frame = format.get_blockalign() as usize;
    let mut buf = vec![0u8; frame * HI / 10];
    let mut checked = Instant::now();
    while !stop.load(Ordering::Relaxed) {
        // loopback clients stay silent while nothing plays: a timeout is not an error
        let _ = event.wait_for_event(200);
        while let Some(n) = cap.get_next_packet_size()? {
            if n == 0 {
                break;
            }
            if buf.len() < n as usize * frame {
                buf.resize(n as usize * frame, 0);
            }
            let (got, info) = cap.read_from_device(&mut buf)?;
            if info.flags.silent {
                // the data of a silent packet is to be ignored
                buf[..got as usize * frame].fill(0);
            }
            let samples = buf[..got as usize * frame]
                .chunks_exact(frame)
                .map(|f| {
                    let v = |i: usize| f32::from_le_bytes([f[i], f[i + 1], f[i + 2], f[i + 3]]);
                    (v(0) + v(4)) * 0.5
                })
                .collect();
            if tx.send(CaptureEvent::Audio(Packet { track, samples, at: Instant::now() })).is_err() {
                return Ok(());
            }
        }
        if let Some(id) = &follow
            && checked.elapsed().as_secs() >= 2
        {
            checked = Instant::now();
            if e.get_default_device(Direction::Capture)?.get_id()? != *id {
                bail!("the default microphone changed");
            }
        }
    }
    let _ = client.stop_stream();
    Ok(())
}
