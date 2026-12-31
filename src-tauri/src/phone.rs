//! What is different on Android: the Kotlin side, permissions, and files leaving through the system's own screens.

use crate::{State, commands};
use engine::{
    android::{call, init, tell},
    audio::Source,
    recorder::{Engine, Event, Start},
};
use jni::{JNIEnv, objects::JClass};
use std::{
    path::{Path, PathBuf},
    sync::{Arc, OnceLock},
};
use tauri::{AppHandle, Manager};

static ENGINE: OnceLock<Arc<Engine>> = OnceLock::new();

#[unsafe(no_mangle)]
pub extern "system" fn Java_com_h1dr0n_tinyparley_Phone_init(env: JNIEnv, class: JClass) {
    if let Err(e) = init(&env, &class) {
        log::error!("{e:#}");
    }
}

/// The Stop button of the notification.
#[unsafe(no_mangle)]
pub extern "system" fn Java_com_h1dr0n_tinyparley_Phone_stopRecordings(_: JNIEnv, _: JClass) {
    if let Some(e) = ENGINE.get() {
        e.active().iter().for_each(|id| e.stop(id));
    }
}

pub fn stop_with(engine: Arc<Engine>) {
    let _ = ENGINE.set(engine);
}

/// Folders of the speech models and of llama.cpp. The models are copied out of the app package after an install.
pub fn bundled(data: &Path) -> anyhow::Result<(PathBuf, PathBuf)> {
    let speech = data.join("speech");
    call("extract", &["models", &speech.to_string_lossy()])?;
    let libraries = call("libraries", &[])?.unwrap_or_default();
    Ok((speech, libraries.into()))
}

/// Permissions and the notification, before the devices are opened.
pub fn prepare(s: &Start) -> anyhow::Result<()> {
    let flag = |on: bool| if on { "1" } else { "0" };
    let mic = s.sources.iter().any(Source::is_mic);
    let system = s.sources.contains(&Source::System);
    call("prepare", &[flag(mic), flag(system)]).map(drop)
}

/// The same for a source that is changed during a recording.
pub fn allow(s: &Source) -> anyhow::Result<()> {
    let flag = |on: bool| if on { "1" } else { "0" };
    call("allow", &[flag(s.is_mic()), flag(*s == Source::System)]).map(drop)
}

/// Keeps the notification true: once nothing is being recorded any more, only processing is left.
pub fn follow(app: &AppHandle, id: &str, e: &Event) {
    if matches!(e, Event::Progress { step: "text", .. })
        && let Some(st) = app.try_state::<State>()
        && st.engine.active().iter().all(|a| a == id)
    {
        tell("ended", &[]);
    }
}

/// The system's file picker for sound and video. What was picked is copied, because the app may read it only for a
/// short time.
#[tauri::command(async)]
pub fn pick(app: AppHandle) -> Result<Vec<String>, String> {
    let dir = picked(&app).map_err(commands::text)?;
    let files = call("pick", &[&dir.to_string_lossy()]).map_err(commands::text)?.unwrap_or_default();
    Ok(files.lines().map(String::from).collect())
}

fn picked(app: &AppHandle) -> tauri::Result<PathBuf> {
    Ok(app.path().app_cache_dir()?.join("picked"))
}

/// Copies of files that were picked and then not added.
pub fn forget_picked(app: &AppHandle) {
    if let Ok(d) = picked(app) {
        let _ = std::fs::remove_dir_all(d);
    }
}

/// Makes the file and hands it to the system's file picker or share sheet. False: the user went back.
#[tauri::command(async)]
pub fn send(app: AppHandle, st: tauri::State<State>, id: String, what: String, name: String, share: bool) -> Result<bool, String> {
    let dir = app.path().app_cache_dir().map_err(commands::text)?.join("export");
    // the previous one: the app that received it has read it by now
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).map_err(commands::text)?;
    let file = dir.join(name.replace(['/', '\0'], " "));
    commands::export(st, id, what, file.clone())?;
    let kind = match file.extension().and_then(|e| e.to_str()) {
        Some("docx") => "application/vnd.openxmlformats-officedocument.wordprocessingml.document",
        Some("m4a") => "audio/mp4",
        Some("md") => "text/markdown",
        Some("srt") => "application/x-subrip",
        _ => "text/plain",
    };
    let path = file.to_string_lossy();
    if share {
        return call("share", &[&path, kind]).map(|_| true).map_err(commands::text);
    }
    let r = call("save", &[&path, kind]).map_err(commands::text);
    let _ = std::fs::remove_file(&file);
    r.map(|r| r.is_some())
}

/// The theme and language in effect, for what the page does not draw itself.
#[tauri::command(async)]
pub fn look(theme: String, lang: String) {
    tell("look", &[&theme, &lang]);
}

#[tauri::command(async)]
pub fn insets() -> String {
    call("insets", &[]).ok().flatten().unwrap_or_default()
}

/// Back on the first page: the app goes to the background and what it is doing continues.
#[tauri::command(async)]
pub fn leave() {
    tell("leave", &[]);
}

#[tauri::command]
pub fn licenses() -> &'static str {
    include_str!("../../LICENSES.md")
}
