//! Newer versions of the app: found on GitHub, and on computers installed from here.

use crate::{
    State,
    commands::{self, Out, text},
};
use engine::update;
use serde::Serialize;
use tauri::AppHandle;

#[derive(Serialize)]
pub struct Found {
    version: String,
    size: u64,
    news: Vec<String>,
}

#[tauri::command(async)]
pub fn check_update(st: tauri::State<State>) -> Out<Option<Found>> {
    let found = update::newer(env!("CARGO_PKG_VERSION")).map_err(text)?;
    if found.is_none() {
        // what an earlier update left behind
        let _ = std::fs::remove_dir_all(&st.updates);
    }
    let answer = found.as_ref().map(|r| Found { version: r.version.clone(), size: r.size, news: r.news.clone() });
    *st.update.lock() = found;
    Ok(answer)
}

/// The release on GitHub: what is new, and on a phone the way to get it.
#[tauri::command(async)]
pub fn open_update(app: AppHandle, st: tauri::State<State>) -> Out<()> {
    let page = st.update.lock().as_ref().map(|r| r.page.clone()).filter(|p| p.starts_with("https://github.com/")).ok_or("no update")?;
    commands::open(&app, &page)
}

/// Downloads the update, puts it in place and starts it. Returns only when that did not work.
#[cfg(not(target_os = "android"))]
#[tauri::command(async)]
pub fn install_update(app: AppHandle, st: tauri::State<State>) -> Out<()> {
    use engine::download;
    use std::sync::atomic::Ordering;
    use tauri::Emitter;

    let r = st.update.lock().clone().ok_or("no update")?;
    let d = &st.updating;
    if d.running.swap(true, Ordering::Relaxed) {
        return Ok(());
    }
    d.cancel.store(false, Ordering::Relaxed);
    let install = || -> anyhow::Result<()> {
        let file = st.updates.join(&r.name);
        let from = download::File { url: &r.url, size: r.size, sha256: &r.sha256 };
        download::fetch(&from, &file, &d.cancel, &mut |have| {
            let _ = app.emit("download", commands::Progress { which: "app", have, size: r.size });
        })?;
        download::check(&file, &r.sha256, &d.cancel)?;
        // asked again here: a recording may have started during the download
        if st.engine.is_busy() || st.engine.store.list("").iter().any(|m| m.status != engine::store::Status::Ready) {
            anyhow::bail!("recordings are not finished");
        }
        start(&file, &r.version)
    };
    let done = install();
    d.running.store(false, Ordering::Relaxed);
    done.map_err(text)?;
    commands::quit(app.clone(), st);
    Ok(())
}

#[cfg(not(target_os = "android"))]
#[tauri::command(async)]
pub fn cancel_update(st: tauri::State<State>) {
    st.updating.cancel.store(true, std::sync::atomic::Ordering::Relaxed);
}

/// The installer replaces the files once this process is gone, and opens the app again.
#[cfg(windows)]
fn start(file: &std::path::Path, _: &str) -> anyhow::Result<()> {
    std::process::Command::new(file).args(["/P", "/R", "/UPDATE"]).spawn()?;
    Ok(())
}

#[cfg(target_os = "macos")]
fn start(file: &std::path::Path, version: &str) -> anyhow::Result<()> {
    use anyhow::Context;
    let exe = std::env::current_exe()?;
    let app = exe.ancestors().nth(3).filter(|p| p.extension().is_some_and(|e| e == "app")).context("not an app bundle")?;
    mac::replace(file, app, version)?;
    // waits for this process to end, then opens the new version
    let wait = r#"while kill -0 "$1" 2>/dev/null; do sleep 0.2; done; open "$2""#;
    std::process::Command::new("/bin/sh").args(["-c", wait, "sh", &std::process::id().to_string()]).arg(app).spawn()?;
    Ok(())
}

#[cfg(target_os = "macos")]
mod mac {
    use anyhow::{Context, Result, bail};
    use std::{ffi::OsStr, fs, path::Path, process::Command};

    fn run(tool: &str, args: &[&OsStr]) -> Result<String> {
        let o = Command::new(tool).args(args).output()?;
        if !o.status.success() {
            bail!("{tool}: {}", String::from_utf8_lossy(&o.stderr).trim());
        }
        Ok(String::from_utf8_lossy(&o.stdout).trim().to_string())
    }

    fn info(app: &Path, key: &str) -> Result<String> {
        let plist = app.join("Contents/Info.plist");
        run("/usr/bin/plutil", &["-extract", key, "raw", "-o", "-"].map(OsStr::new).into_iter().chain([plist.as_os_str()]).collect::<Vec<_>>())
    }

    /// Puts the app in the disk image where `app` is. The old one stays until the new one is complete.
    pub fn replace(image: &Path, app: &Path, version: &str) -> Result<()> {
        let volume = image.with_extension("volume");
        fs::create_dir_all(&volume)?;
        let flags = ["attach", "-nobrowse", "-readonly", "-noautoopen", "-mountpoint"].map(OsStr::new);
        run("/usr/bin/hdiutil", &flags.into_iter().chain([volume.as_os_str(), image.as_os_str()]).collect::<Vec<_>>())?;
        let done = copy(&volume, app, version);
        let _ = run("/usr/bin/hdiutil", &[OsStr::new("detach"), OsStr::new("-force"), volume.as_os_str()]);
        done
    }

    fn copy(volume: &Path, app: &Path, version: &str) -> Result<()> {
        let from = volume.join("Tiny Parley.app");
        if info(&from, "CFBundleIdentifier")? != info(app, "CFBundleIdentifier")? || info(&from, "CFBundleShortVersionString")? != version {
            bail!("the download is not this version of the app");
        }
        run("/usr/bin/codesign", &[OsStr::new("--verify"), OsStr::new("--deep"), OsStr::new("--strict"), from.as_os_str()])?;
        // beside the app, so that the last step is a rename
        let (new, old) = (app.with_extension("new"), app.with_extension("old"));
        for left in [&new, &old] {
            if left.exists() {
                fs::remove_dir_all(left)?;
            }
        }
        if let Err(e) = run("/usr/bin/ditto", &[from.as_os_str(), new.as_os_str()]) {
            let _ = fs::remove_dir_all(&new);
            return Err(e.context("the app cannot be replaced where it is"));
        }
        fs::rename(app, &old).context("the app cannot be replaced where it is")?;
        if let Err(e) = fs::rename(&new, app) {
            fs::rename(&old, app)?;
            return Err(e).context("the app cannot be replaced where it is");
        }
        let _ = fs::remove_dir_all(old);
        Ok(())
    }

    /// `IMAGE=<dmg> APP=<a copy of an older version> VERSION=<of the image> cargo test -p tiny-parley replaces -- --ignored`
    #[test]
    #[ignore = "needs a disk image"]
    fn replaces_the_app() {
        let get = |k| std::env::var(k).unwrap();
        let (image, app) = (get("IMAGE"), get("APP"));
        let (image, app) = (Path::new(&image), Path::new(&app));
        assert!(replace(image, app, "9.9.9").is_err());
        assert_ne!(info(app, "CFBundleShortVersionString").unwrap(), get("VERSION"));
        replace(image, app, &get("VERSION")).unwrap();
        assert_eq!(info(app, "CFBundleShortVersionString").unwrap(), get("VERSION"));
        assert!(!app.with_extension("old").exists() && !app.with_extension("new").exists());
    }
}
