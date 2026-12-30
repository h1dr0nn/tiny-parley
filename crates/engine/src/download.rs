//! Large files fetched on request: resumed after an interruption and checked before use.

use anyhow::{Context, Result, bail};
use sha2::{Digest, Sha256};
use std::{
    fs,
    io::{Read, Write},
    path::Path,
    sync::atomic::{AtomicBool, Ordering},
    time::{Duration, Instant},
};

/// A connection that sends nothing for this long is given up.
const SILENCE: Duration = Duration::from_secs(if cfg!(test) { 1 } else { 45 });

pub struct File<'a> {
    pub url: &'a str,
    pub size: u64,
    pub sha256: &'a str,
}

/// Fetches `f` to `to`. `progress` gets the bytes on disk so far, about 10 times a second. A cancelled or broken
/// download continues where it stopped the next time.
pub fn fetch(f: &File, to: &Path, cancel: &AtomicBool, progress: &mut dyn FnMut(u64)) -> Result<()> {
    if to.is_file() {
        return Ok(());
    }
    fs::create_dir_all(to.parent().context("no folder")?)?;
    let part = to.with_extension("part");
    let http: ureq::Agent = ureq::Agent::config_builder()
        .tls_config(ureq::tls::TlsConfig::builder().provider(ureq::tls::TlsProvider::NativeTls).build())
        .timeout_connect(Some(Duration::from_secs(20)))
        .timeout_recv_response(Some(Duration::from_secs(60)))
        .build()
        .into();
    let mut tries = 0;
    loop {
        let have = fs::metadata(&part).map_or(0, |m| m.len());
        if have >= f.size {
            break;
        }
        match piece(&http, f, &part, have, cancel, progress) {
            Ok(()) => {}
            Err(e) if cancel.load(Ordering::Relaxed) => return Err(e),
            Err(e) => {
                // only failures in a row count: a long download may be interrupted many times
                tries = if fs::metadata(&part).map_or(0, |m| m.len()) > have { 1 } else { tries + 1 };
                if tries >= 4 {
                    return Err(e);
                }
                log::warn!("download: {e:#}");
                std::thread::sleep(Duration::from_secs(2 * tries));
            }
        }
    }
    let sum = hash(&part, &AtomicBool::new(false))?;
    if sum != f.sha256 {
        fs::remove_file(&part)?;
        bail!("the downloaded file is damaged; please download it again");
    }
    fs::rename(&part, to)?;
    Ok(())
}

fn hash(file: &Path, cancel: &AtomicBool) -> Result<String> {
    let mut h = Sha256::new();
    let mut r = fs::File::open(file)?;
    let mut buf = vec![0; 1 << 20];
    loop {
        if cancel.load(Ordering::Relaxed) {
            bail!("cancelled");
        }
        let n = r.read(&mut buf)?;
        if n == 0 {
            break;
        }
        h.update(&buf[..n]);
    }
    Ok(h.finalize().iter().map(|b| format!("{b:02x}")).collect())
}

/// Checks a file that was fetched before. Disks do lose data, and a damaged model writes nonsense. A damaged file is
/// removed, so that it can be downloaded again.
pub fn check(file: &Path, sha256: &str, cancel: &AtomicBool) -> Result<()> {
    if hash(file, cancel)? != sha256 {
        fs::remove_file(file)?;
        bail!("the model file is damaged; please download it again");
    }
    Ok(())
}

fn piece(
    http: &ureq::Agent,
    f: &File,
    part: &Path,
    have: u64,
    cancel: &AtomicBool,
    progress: &mut dyn FnMut(u64),
) -> Result<()> {
    let r = http.get(f.url).header("range", format!("bytes={have}-")).call().context("the download server cannot be reached")?;
    // a server that ignores the range starts from the beginning
    let resumed = r.status().as_u16() == 206;
    let mut out = fs::OpenOptions::new().create(true).write(true).append(resumed).truncate(!resumed).open(part)?;
    let mut have = if resumed { have } else { 0 };
    let mut body = r.into_body().into_with_config().limit(f.size + 1).reader();
    // read elsewhere: a connection that went silent must not keep this from noticing
    let (tx, rx) = crossbeam_channel::bounded::<std::io::Result<Vec<u8>>>(4);
    std::thread::spawn(move || {
        loop {
            let mut buf = vec![0; 256 << 10];
            let r = body.read(&mut buf).map(|n| {
                buf.truncate(n);
                buf
            });
            let last = r.as_ref().map_or(true, |b| b.is_empty());
            if tx.send(r).is_err() || last {
                return;
            }
        }
    });
    let mut heard = Instant::now();
    let mut told = Instant::now();
    loop {
        if cancel.load(Ordering::Relaxed) {
            bail!("cancelled");
        }
        let buf = match rx.recv_timeout(Duration::from_millis(200)) {
            Ok(b) => b?,
            Err(_) if heard.elapsed() < SILENCE => continue,
            Err(_) => bail!("the connection was interrupted"),
        };
        heard = Instant::now();
        if buf.is_empty() {
            break;
        }
        out.write_all(&buf).context("the file could not be written")?;
        have += buf.len() as u64;
        if told.elapsed() > Duration::from_millis(100) {
            told = Instant::now();
            progress(have);
        }
    }
    progress(have);
    if have < f.size {
        bail!("the connection was interrupted");
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{
        io::{BufRead, BufReader},
        net::TcpListener,
    };

    #[test]
    fn resumes_after_a_break_and_checks_the_content() {
        let data: Vec<u8> = (0..300_000u32).map(|i| (i % 251) as u8).collect();
        let sum: String = Sha256::digest(&data).iter().map(|b| format!("{b:02x}")).collect();
        let l = TcpListener::bind("127.0.0.1:0").unwrap();
        let url = format!("http://{}/m", l.local_addr().unwrap());
        let d = data.clone();
        std::thread::spawn(move || {
            // the first answer breaks off half way
            for (n, s) in l.incoming().enumerate() {
                let mut s = s.unwrap();
                let mut from = 0;
                for line in BufReader::new(s.try_clone().unwrap()).lines().map_while(Result::ok) {
                    if let Some(v) = line.to_lowercase().strip_prefix("range: bytes=") {
                        from = v.trim_end_matches('-').parse().unwrap();
                    }
                    if line.is_empty() {
                        break;
                    }
                }
                let rest = &d[from..];
                write!(s, "HTTP/1.1 206 Partial Content\r\ncontent-length: {}\r\nconnection: close\r\n\r\n", rest.len()).unwrap();
                let _ = s.write_all(if n == 0 { &rest[..150_000] } else { rest });
            }
        });
        let dir = crate::store::tests::temp("download");
        let to = dir.join("m.bin");
        let f = File { url: &url, size: data.len() as u64, sha256: &sum };
        fetch(&f, &to, &AtomicBool::new(false), &mut |_| {}).unwrap();
        assert_eq!(fs::read(&to).unwrap(), data);
        fs::remove_file(&to).unwrap();
        let bad = File { sha256: "00", ..f };
        assert!(fetch(&bad, &to, &AtomicBool::new(false), &mut |_| {}).unwrap_err().to_string().contains("damaged"));
        assert!(!to.exists() && !to.with_extension("part").exists());
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn a_silent_connection_can_be_cancelled_and_gives_up() {
        let l = TcpListener::bind("127.0.0.1:0").unwrap();
        let url = format!("http://{}/m", l.local_addr().unwrap());
        std::thread::spawn(move || {
            let mut open = vec![];
            for s in l.incoming().flatten() {
                let mut s = s;
                let _ = write!(s, "HTTP/1.1 206 Partial Content\r\ncontent-length: 1000\r\n\r\nabc");
                open.push(s);
            }
        });
        let dir = crate::store::tests::temp("silent");
        let f = File { url: &url, size: 1000, sha256: "" };
        let http = ureq::Agent::new_with_defaults();
        let try_it = |cancel: bool| {
            let began = Instant::now();
            let e = piece(&http, &f, &dir.join("p"), 0, &AtomicBool::new(cancel), &mut |_| {}).unwrap_err();
            (e.to_string(), began.elapsed())
        };
        fs::create_dir_all(&dir).unwrap();
        let (e, t) = try_it(false);
        assert!(e.contains("interrupted") && t < Duration::from_secs(5), "{e} {t:?}");
        assert_eq!(try_it(true).0, "cancelled");
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn removes_a_model_that_was_damaged_on_disk() {
        let dir = crate::store::tests::temp("damaged");
        fs::create_dir_all(&dir).unwrap();
        let (to, no) = (dir.join("m.gguf"), AtomicBool::new(false));
        fs::write(&to, b"good").unwrap();
        let sum = hash(&to, &no).unwrap();
        check(&to, &sum, &no).unwrap();
        fs::write(&to, b"goop").unwrap();
        assert!(check(&to, &sum, &no).unwrap_err().to_string().contains("damaged"));
        assert!(!to.exists());
        fs::remove_dir_all(dir).unwrap();
    }
}
