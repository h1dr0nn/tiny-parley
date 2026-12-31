//! Everything the interface can ask for. Slow ones are async so that the window stays responsive.

use crate::{Model, State, default_folder, settings, settings::Settings};
use engine::{
    asr::Lang,
    audio, download, export,
    llm::{self, Llm, Provider},
    recorder::{Import, Start},
    store::{Entry, Meeting},
};
use serde::{Deserialize, Serialize};
use std::{
    path::PathBuf,
    sync::atomic::{AtomicBool, Ordering},
};
use tauri::{AppHandle, Emitter, Manager};
#[cfg(not(target_os = "android"))]
use tauri_plugin_opener::OpenerExt;

pub type Out<T> = Result<T, String>;

pub fn text(e: impl Into<anyhow::Error>) -> String {
    format!("{:#}", e.into())
}

#[cfg(not(target_os = "android"))]
pub fn theme(t: settings::Theme) -> Option<tauri::Theme> {
    use settings::Theme;
    match t {
        Theme::Auto => None,
        Theme::Light => Some(tauri::Theme::Light),
        Theme::Dark => Some(tauri::Theme::Dark),
    }
}

#[derive(Deserialize, Clone, Copy)]
#[serde(rename_all = "lowercase")]
pub enum Which {
    Translation,
    Gemma,
    Qwen,
}

impl From<Which> for Model {
    fn from(w: Which) -> Model {
        match w {
            Which::Translation => Model::Translation,
            Which::Gemma => Model::Gemma,
            Which::Qwen => Model::Qwen,
        }
    }
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ModelState {
    ready: bool,
    downloading: bool,
    size: u64,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AppState {
    settings: Settings,
    /// The interface language in effect.
    lang: Lang,
    folder: PathBuf,
    os: &'static str,
    per_app: bool,
    version: &'static str,
    translation: ModelState,
    gemma: ModelState,
    qwen: ModelState,
    /// Which of these two writes summaries.
    local_model: &'static str,
    claude_code: bool,
    /// Providers with a stored key.
    keys: Vec<Provider>,
    /// A model is attached and ready to use.
    can_summarize: bool,
    active: Vec<String>,
}

fn model_state(st: &State, m: Model) -> ModelState {
    ModelState {
        ready: st.has(m),
        downloading: st.downloads[m.index()].running.load(Ordering::Relaxed),
        size: m.file().1.size,
    }
}

#[tauri::command(async)]
pub fn state(st: tauri::State<State>) -> AppState {
    let settings = st.settings.lock().clone();
    AppState {
        lang: settings.lang(),
        local_model: st.local_model(&settings).name(),
        settings,
        folder: st.engine.store.root(),
        os: std::env::consts::OS,
        per_app: audio::PER_APP,
        version: env!("CARGO_PKG_VERSION"),
        translation: model_state(&st, Model::Translation),
        gemma: model_state(&st, Model::Gemma),
        qwen: model_state(&st, Model::Qwen),
        claude_code: llm::claude_path().is_some(),
        keys: [Provider::Anthropic, Provider::OpenAi, Provider::Gemini, Provider::Custom]
            .into_iter()
            .filter(|p| !settings::key(*p).is_empty())
            .collect(),
        can_summarize: st.llm().is_some(),
        active: st.engine.active(),
    }
}

#[derive(Serialize)]
pub struct Sources {
    mics: Vec<audio::Device>,
    apps: Vec<audio::App>,
}

#[tauri::command(async)]
pub fn sources() -> Out<Sources> {
    Ok(Sources { mics: audio::microphones().map_err(text)?, apps: audio::apps().unwrap_or_default() })
}

#[tauri::command(async)]
pub fn list(st: tauri::State<State>, query: String) -> Vec<Entry> {
    st.engine.store.list(&query)
}

#[derive(Serialize)]
pub struct Opened {
    #[serde(flatten)]
    meeting: Meeting,
    writing: bool,
    folder: Option<PathBuf>,
}

#[tauri::command(async)]
pub fn get(st: tauri::State<State>, id: String) -> Out<Opened> {
    let mut meeting = st.engine.store.get(&id).ok_or("recording not found")?;
    // word times are for the engine
    meeting.segments.iter_mut().for_each(|s| s.words.clear());
    Ok(Opened { meeting, writing: st.engine.is_writing(&id), folder: st.engine.store.dir(&id) })
}

#[tauri::command(async)]
pub fn start(st: tauri::State<State>, options: Start) -> Out<Meeting> {
    #[cfg(target_os = "android")]
    crate::phone::prepare(&options).map_err(text)?;
    let r = st.engine.start(options).map_err(text);
    #[cfg(target_os = "android")]
    if r.is_err() {
        engine::android::tell("cancel", &[]);
    }
    r
}

/// Adds files that were recorded with something else.
#[tauri::command(async)]
pub fn import_files(st: tauri::State<State>, options: Import) -> Out<Meeting> {
    st.engine.import(options).map_err(text)
}

#[tauri::command(async)]
pub fn cancel_import(st: tauri::State<State>, id: String) -> Out<()> {
    st.engine.cancel_import(&id).map_err(text)
}

#[tauri::command(async)]
pub fn stop(st: tauri::State<State>, id: String) {
    st.engine.stop(&id);
}

#[tauri::command(async)]
pub fn pause(st: tauri::State<State>, id: String, paused: bool) {
    st.engine.pause(&id, paused);
    #[cfg(target_os = "android")]
    engine::android::tell("paused", &[if paused { "1" } else { "0" }]);
}

/// Changes a source of a running recording; without one it is turned off.
#[tauri::command(async)]
pub fn set_source(st: tauri::State<State>, id: String, track: usize, source: Option<audio::Source>) -> Out<()> {
    #[cfg(target_os = "android")]
    if let Some(s) = &source {
        crate::phone::allow(s).map_err(text)?;
    }
    let r = st.engine.set_source(&id, track, source).map_err(text);
    #[cfg(target_os = "android")]
    engine::android::tell("unused", &[]);
    r
}

#[tauri::command(async)]
pub fn set_target(st: tauri::State<State>, id: String, target: Option<Lang>) -> Out<()> {
    st.engine.set_target(&id, target).map_err(text)
}

fn done(r: anyhow::Result<Meeting>) -> Out<()> {
    r.map(drop).map_err(text)
}

#[tauri::command(async)]
pub fn set_title(st: tauri::State<State>, id: String, title: String) -> Out<()> {
    done(st.engine.set_title(&id, &title))
}

#[tauri::command(async)]
pub fn name_speaker(st: tauri::State<State>, id: String, key: String, name: String) -> Out<()> {
    done(st.engine.name_speaker(&id, &key, &name))
}

#[tauri::command(async)]
pub fn merge_speakers(st: tauri::State<State>, id: String, from: String, to: String) -> Out<()> {
    done(st.engine.merge_speakers(&id, &from, &to))
}

#[tauri::command(async)]
pub fn move_segment(st: tauri::State<State>, id: String, segment: u32, to: Option<String>) -> Out<()> {
    done(st.engine.move_segment(&id, segment, to.as_deref()))
}

#[tauri::command(async)]
pub fn edit_segment(
    st: tauri::State<State>,
    id: String,
    segment: u32,
    text: String,
    translation: Option<String>,
) -> Out<()> {
    done(st.engine.edit_segment(&id, segment, &text, translation.as_deref()))
}

#[tauri::command(async)]
pub fn edit_summary(st: tauri::State<State>, id: String, text: String) -> Out<()> {
    done(st.engine.edit_summary(&id, &text))
}

#[tauri::command(async)]
pub fn summarize(st: tauri::State<State>, id: String, template: String, extra: String, lang: Option<Lang>) -> Out<()> {
    let llm = st.llm().ok_or("no model attached")?;
    let mut ask = st.ask(template);
    ask.lang = lang;
    ask.extra = format!("{}\n{extra}", ask.extra).trim().to_string();
    st.engine.summarize(&id, llm, ask);
    Ok(())
}

#[tauri::command(async)]
pub fn cancel_summary(st: tauri::State<State>, id: String) {
    st.engine.cancel_summary(&id);
}

/// `path` was picked by the user in a save dialog; its extension decides the format.
#[tauri::command(async)]
pub fn export(st: tauri::State<State>, id: String, what: String, path: PathBuf) -> Out<()> {
    let m = st.engine.store.get(&id).ok_or("recording not found")?;
    let ui = st.settings.lock().lang();
    let ext = path.extension().and_then(|e| e.to_str()).unwrap_or("").to_lowercase();
    let write = |s: String| std::fs::write(&path, s).map_err(text);
    match (what.as_str(), ext.as_str()) {
        ("summary", "docx") => export::summary_docx(&m, ui, &path).map_err(text),
        ("summary", _) => write(format!("# {}\n\n{}\n", m.title, m.summary.as_deref().unwrap_or(""))),
        ("audio", _) => {
            let from = st.engine.audio_file(&id).ok_or("there is no audio file")?;
            std::fs::copy(from, &path).map(drop).map_err(text)
        }
        (_, "docx") => export::transcript_docx(&m, ui, &path).map_err(text),
        (_, "srt") => write(export::srt(&m)),
        (_, "md") => write(export::transcript_md(&m, ui)),
        _ => write(export::transcript_text(&m, ui)),
    }
}

/// A folder or a web page, in the program the system has for it.
#[cfg(not(target_os = "android"))]
pub fn open(app: &AppHandle, what: &str) -> Out<()> {
    if what.starts_with("https://") || what.contains("settings:") || what.contains("systempreferences:") {
        app.opener().open_url(what, None::<&str>).map_err(text)
    } else {
        app.opener().open_path(what, None::<&str>).map_err(text)
    }
}

#[cfg(target_os = "android")]
pub fn open(_: &AppHandle, what: &str) -> Out<()> {
    engine::android::call("web", &[what]).map(drop).map_err(text)
}

#[tauri::command(async)]
pub fn reveal(app: AppHandle, st: tauri::State<State>, id: Option<String>) -> Out<()> {
    let dir = match id {
        Some(id) => st.engine.store.dir(&id).ok_or("recording not found")?,
        None => st.engine.store.root(),
    };
    open(&app, &dir.to_string_lossy())
}

#[tauri::command(async)]
pub fn trash(st: tauri::State<State>, id: String) -> Out<()> {
    st.engine.trash(&id).map_err(text)
}

#[tauri::command(async)]
pub fn audio(st: tauri::State<State>, id: String) -> Option<PathBuf> {
    st.engine.audio_file(&id)
}

#[tauri::command(async)]
pub fn save_settings(app: AppHandle, st: tauri::State<State>, settings: Settings) -> Out<()> {
    // held throughout: two saves at once must not mix
    let mut now = st.settings.lock();
    let folder = settings.folder.clone().unwrap_or_else(|| default_folder(&app));
    if folder != st.engine.store.root() {
        if !st.engine.active().is_empty() || !st.engine.store.unfinished().is_empty() || st.engine.is_busy() {
            return Err("recordings are in progress".into());
        }
        st.engine.store.set_root(&folder).map_err(text)?;
        app.asset_protocol_scope().allow_directory(&folder, true).map_err(text)?;
    }
    settings.save(&st.settings_path).map_err(text)?;
    *st.engine.ui.lock() = settings.lang();
    #[cfg(not(target_os = "android"))]
    let look = theme(settings.theme);
    *now = settings;
    drop(now);
    #[cfg(not(target_os = "android"))]
    if let Some(w) = app.get_webview_window("main") {
        let _ = w.set_theme(look);
    }
    Ok(())
}

#[tauri::command(async)]
pub fn set_key(provider: Provider, key: String) -> Out<()> {
    settings::set_key(provider, &key).map_err(text)
}

#[tauri::command(async)]
pub fn list_models(provider: Provider, base_url: String) -> Out<Vec<String>> {
    Llm { provider, model: String::new(), base_url, key: settings::key(provider) }.models().map_err(text)
}

#[tauri::command(async)]
pub fn claude_login() -> Out<()> {
    llm::claude_login().map_err(text)
}

/// A tiny request to the attached model: shows that key, address and model work together.
#[tauri::command(async)]
pub fn test_model(st: tauri::State<State>) -> Out<()> {
    let llm = st.llm().ok_or("no model attached")?;
    llm.run("Reply with the single word OK.", "OK?", &AtomicBool::new(false), &mut |_| {}).map(drop).map_err(text)
}

#[derive(Clone, Serialize)]
pub struct Progress {
    pub which: &'static str,
    pub have: u64,
    pub size: u64,
}

/// Returns once the model is ready to use.
#[tauri::command(async)]
pub fn download_model(app: AppHandle, st: tauri::State<State>, which: Which) -> Out<()> {
    let m = Model::from(which);
    let d = &st.downloads[m.index()];
    if d.running.swap(true, Ordering::Relaxed) {
        return Ok(());
    }
    d.cancel.store(false, Ordering::Relaxed);
    let (name, file) = m.file();
    // a phone would stop the download when its screen turns off
    #[cfg(target_os = "android")]
    let _awake = engine::awake::Awake::hold();
    let which = m.name();
    let r = download::fetch(&file, &st.models.join(name), &d.cancel, &mut |have| {
        let _ = app.emit("download", Progress { which, have, size: file.size });
    });
    d.running.store(false, Ordering::Relaxed);
    r.map_err(text)
}

#[tauri::command(async)]
pub fn cancel_download(st: tauri::State<State>, which: Which) {
    st.downloads[Model::from(which).index()].cancel.store(true, Ordering::Relaxed);
}

#[tauri::command(async)]
pub fn remove_model(st: tauri::State<State>, which: Which) -> Out<()> {
    std::fs::remove_file(st.models.join(Model::from(which).file().0)).map_err(text)
}

/// Text on the clipboard: pages may not read it themselves without asking the user each time.
#[cfg(target_os = "android")]
#[tauri::command(async)]
pub fn clipboard() -> Out<String> {
    Err("the page can paste by itself".into())
}

#[cfg(not(target_os = "android"))]
#[tauri::command(async)]
pub fn clipboard() -> Out<String> {
    arboard::Clipboard::new().and_then(|mut c| c.get_text()).map_err(text)
}

/// Only the pages the interface links to.
#[tauri::command(async)]
pub fn open_link(app: AppHandle, link: String) -> Out<()> {
    #[cfg(not(target_os = "android"))]
    if link == "licenses" {
        let file = app.path().resource_dir().map_err(text)?.join("LICENSES.md");
        return app.opener().reveal_item_in_dir(file).map_err(text);
    }
    let url = match link.as_str() {
        "source" => "https://github.com/h1dr0nn/tiny-parley",
        "issues" => "https://github.com/h1dr0nn/tiny-parley/issues",
        "anthropic" => "https://platform.claude.com/settings/keys",
        "openai" => "https://platform.openai.com/api-keys",
        "gemini" => "https://aistudio.google.com/apikey",
        #[cfg(target_os = "android")]
        "sound" => return engine::android::call("permissions", &[]).map(drop).map_err(text),
        #[cfg(not(target_os = "android"))]
        "sound" if cfg!(windows) => "ms-settings:privacy-microphone",
        #[cfg(not(target_os = "android"))]
        "sound" => "x-apple.systempreferences:com.apple.preference.security?Privacy_Microphone",
        "capture" => "x-apple.systempreferences:com.apple.preference.security?Privacy_ScreenCapture",
        _ => return Err("unknown link".into()),
    };
    open(&app, url)
}

/// Closes the app; recordings in progress are saved and finished at the next start.
#[tauri::command(async)]
pub fn quit(app: AppHandle, st: tauri::State<State>) {
    st.quitting.store(true, Ordering::Relaxed);
    st.engine.shut_down();
    app.exit(0);
}
