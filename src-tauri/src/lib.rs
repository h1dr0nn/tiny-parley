//! Desktop shell: windows, settings, model downloads and the commands the interface calls.

mod commands;
#[cfg(target_os = "android")]
mod phone;
mod settings;
mod update;

use engine::{
    download,
    llm::{Llm, Provider},
    recorder::{Ask, Emit, Engine, Event, ModelFile, Paths},
};
use parking_lot::Mutex;
use serde::Serialize;
use settings::Settings;
use std::{
    path::{Path, PathBuf},
    sync::{
        Arc, OnceLock,
        atomic::{AtomicBool, Ordering},
    },
};
use tauri::{AppHandle, Emitter, Manager, WebviewUrl, WebviewWindowBuilder, WindowEvent};

/// Files the app fetches the first time they are needed. Revisions are pinned: the content never changes.
#[derive(Clone, Copy)]
pub enum Model {
    Translation,
    /// Summaries, small enough for a phone.
    Gemma,
    /// Summaries, for computers.
    Qwen,
}

impl Model {
    /// The ones that write summaries.
    pub const LOCAL: [Model; 2] = [Model::Gemma, Model::Qwen];

    pub fn name(self) -> &'static str {
        match self {
            Model::Translation => "translation",
            Model::Gemma => "gemma",
            Model::Qwen => "qwen",
        }
    }

    fn index(self) -> usize {
        self as usize
    }

    fn at(self, models: &Path) -> ModelFile {
        let (name, f) = self.file();
        ModelFile { path: models.join(name), sha256: f.sha256.into() }
    }

    fn file(self) -> (&'static str, download::File<'static>) {
        match self {
            Model::Translation => (
                "Hy-MT3-1.8B-Q4_K_M.gguf",
                download::File {
                    url: "https://huggingface.co/tencent/Hy-MT3-1.8B-GGUF/resolve/02969629feae5b30a9c084179517a5de188f8862/Hy-MT3-1.8B-Q4_K_M.gguf",
                    size: 1_348_432_160,
                    sha256: "bae6e591103654ff43ef0de7d1492f6e6df1f955505f6bb2cc52e86fc399a942",
                },
            ),
            Model::Gemma => (
                "gemma-4-E2B-it-qat-UD-Q4_K_XL.gguf",
                download::File {
                    url: "https://huggingface.co/unsloth/gemma-4-E2B-it-qat-GGUF/resolve/66a399f68ddd113b06dff02fca9523e55465d11d/gemma-4-E2B-it-qat-UD-Q4_K_XL.gguf",
                    size: 2_620_370_976,
                    sha256: "e531007218dfab990486a5de7676a6932d6ea8dea233d1f698d7c21cf8a16889",
                },
            ),
            Model::Qwen => (
                "Qwen3.5-4B-Q4_K_M.gguf",
                download::File {
                    url: "https://huggingface.co/ggml-org/Qwen3.5-4B-GGUF/resolve/8d43d974efc48399cb58957ad49c8b26bf5a109c/Qwen3.5-4B-Q4_K_M.gguf",
                    size: 3_032_091_584,
                    sha256: "217002fa8008ef4fc6d548353a3aebef055a96e6ff8e0e2c0953ef8254a89c14",
                },
            ),
        }
    }
}

#[derive(Default)]
struct Download {
    running: AtomicBool,
    cancel: AtomicBool,
}

pub struct State {
    engine: Arc<Engine>,
    settings: Mutex<Settings>,
    settings_path: PathBuf,
    models: PathBuf,
    downloads: [Download; 3],
    /// A newer version of the app, once one was found, and where it is downloaded to.
    update: Mutex<Option<engine::update::Release>>,
    updates: PathBuf,
    updating: Download,
    /// The user confirmed closing while recording.
    quitting: AtomicBool,
}

#[derive(Clone, Serialize)]
struct Message<'a> {
    id: &'a str,
    event: Event,
}

impl State {
    fn llm(&self) -> Option<Llm> {
        let s = self.settings.lock();
        let provider = s.provider?;
        if provider == Provider::Local {
            let m = self.local_model(&s);
            return self.has(m).then(|| Llm { provider, model: m.name().into(), base_url: String::new(), key: String::new() });
        }
        let key = settings::key(provider);
        let needs_key = matches!(provider, Provider::Anthropic | Provider::OpenAi | Provider::Gemini);
        let model = s.models.get(&provider).cloned().unwrap_or_default();
        if needs_key && key.is_empty() || model.is_empty() {
            return None;
        }
        Some(Llm { provider, model, base_url: s.base_url.clone(), key })
    }

    /// The model for summaries on this device: the chosen one if it is there, else one that is.
    fn local_model(&self, s: &Settings) -> Model {
        let chosen = s.models.get(&Provider::Local).and_then(|n| Model::LOCAL.into_iter().find(|m| m.name() == n));
        let there = chosen.into_iter().chain(Model::LOCAL).find(|m| self.has(*m));
        there.or(chosen).unwrap_or(Model::Gemma)
    }

    fn has(&self, m: Model) -> bool {
        self.models.join(m.file().0).is_file()
    }

    fn ask(&self, template: String) -> Ask {
        let s = self.settings.lock();
        Ask { template, lang: s.summary_lang, extra: s.instructions.clone() }
    }
}

fn default_folder(app: &AppHandle) -> PathBuf {
    // private to the app: other apps get a copy when the user exports or shares one
    #[cfg(target_os = "android")]
    if let Ok(d) = data_dir(app) {
        return d.join("recordings");
    }
    let p = app.path();
    p.document_dir().or_else(|_| p.home_dir()).unwrap_or_default().join("Tiny Parley")
}

/// Where settings, models and the log live.
fn data_dir(app: &AppHandle) -> tauri::Result<PathBuf> {
    #[cfg(feature = "sim")]
    if let Some(d) = std::env::var_os("TINY_PARLEY_DATA") {
        return Ok(d.into());
    }
    app.path().app_local_data_dir()
}

fn setup(app: &mut tauri::App) -> Result<(), Box<dyn std::error::Error>> {
    let handle = app.handle().clone();
    let data = data_dir(&handle)?;
    std::fs::create_dir_all(&data)?;
    start_log(&data);
    let settings_path = data.join("settings.json");
    let mut settings = Settings::load(&settings_path);
    let models = data.join("models");
    #[cfg(target_os = "android")]
    let (speech, llama) = phone::bundled(&data)?;
    #[cfg(not(target_os = "android"))]
    let (speech, llama) = {
        let resources = app.path().resource_dir()?;
        (resources.join("models"), resources.join("llama"))
    };
    let paths = Paths {
        models: speech,
        llama,
        translation_model: Model::Translation.at(&models),
        summary_models: Model::LOCAL.map(|m| (m.name(), m.at(&models))).to_vec(),
    };

    // the engine calls this before the state below exists
    let state: Arc<OnceLock<AppHandle>> = Arc::default();
    let emit: Emit = {
        let state = state.clone();
        Arc::new(move |id: &str, event: Event| {
            let Some(app) = state.get() else { return };
            let ready = matches!(event, Event::Ready);
            #[cfg(target_os = "android")]
            phone::follow(app, id, &event);
            let _ = app.emit("engine", Message { id, event });
            if ready {
                after_recording(app, id);
            }
        })
    };
    let folder = settings.folder.clone().unwrap_or_else(|| default_folder(&handle));
    let engine = match Engine::new(&folder, paths.clone(), settings.lang(), emit.clone()) {
        Ok(e) => e,
        // a removed drive must not lock the user out of the app
        Err(e) if settings.folder.is_some() => {
            log::error!("{}: {e:#}", folder.display());
            settings.folder = None;
            Engine::new(&default_folder(&handle), paths, settings.lang(), emit)?
        }
        Err(e) => return Err(e.into()),
    };
    app.asset_protocol_scope().allow_directory(engine.store.root(), true)?;
    app.manage(State {
        engine: engine.clone(),
        settings: Mutex::new(settings.clone()),
        settings_path,
        models,
        downloads: Default::default(),
        update: Mutex::new(None),
        updates: data.join("updates"),
        updating: Download::default(),
        quitting: AtomicBool::new(false),
    });
    let _ = state.set(handle.clone());
    #[cfg(target_os = "android")]
    phone::stop_with(engine.clone());
    #[cfg(target_os = "android")]
    if engine.store.unfinished().is_empty() {
        phone::forget_picked(&handle);
    }
    engine.warm_up();
    engine.resume_unfinished();
    open_window(&handle, &settings)?;
    Ok(())
}

#[cfg(target_os = "android")]
fn open_window(app: &AppHandle, _: &Settings) -> tauri::Result<()> {
    WebviewWindowBuilder::new(app, "main", WebviewUrl::default()).build().map(drop)
}

#[cfg(not(target_os = "android"))]
fn open_window(app: &AppHandle, s: &Settings) -> tauri::Result<()> {
    let w = WebviewWindowBuilder::new(app, "main", WebviewUrl::default())
        .title("Tiny Parley")
        .inner_size(1180.0, 760.0)
        .min_inner_size(860.0, 560.0)
        .center()
        .theme(commands::theme(s.theme))
        // shown by the page once it has drawn, so there is no white flash
        .visible(false);
    #[cfg(target_os = "macos")]
    let w = w
        .title_bar_style(tauri::TitleBarStyle::Overlay)
        .hidden_title(true)
        .traffic_light_position(tauri::LogicalPosition::new(20.0, 26.0));
    // the page draws the title bar; the system still adds the shadow, rounded corners and snapping
    #[cfg(windows)]
    let w = w.decorations(false).shadow(true);
    w.build()?;
    Ok(())
}

/// Writes the summary as soon as a recording is finished, when a model is attached.
fn after_recording(app: &AppHandle, id: &str) {
    let st = app.state::<State>();
    if st.settings.lock().manual_summary {
        return;
    }
    let fresh = st.engine.store.get(id).is_some_and(|m| m.summary.is_none() && !m.segments.is_empty());
    if let Some(llm) = st.llm().filter(|_| fresh) {
        st.engine.summarize(id, llm, st.ask(String::new()));
    }
}

fn start_log(dir: &std::path::Path) {
    use simplelog::*;
    let path = dir.join("tiny-parley.log");
    if std::fs::metadata(&path).is_ok_and(|m| m.len() > 2_000_000) {
        let _ = std::fs::rename(&path, dir.join("tiny-parley.old.log"));
    }
    let Ok(f) = std::fs::OpenOptions::new().create(true).append(true).open(path) else { return };
    let mut c = ConfigBuilder::new();
    c.set_time_format_rfc3339();
    c.add_filter_allow_str("tiny_parley").add_filter_allow_str("engine");
    let _ = WriteLogger::init(LevelFilter::Info, c.build(), f);
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    let app = tauri::Builder::default();
    #[cfg(not(target_os = "android"))]
    let app = app
        .plugin(tauri_plugin_single_instance::init(|app, _, _| {
            if let Some(w) = app.get_webview_window("main") {
                let _ = w.unminimize();
                let _ = w.set_focus();
            }
        }))
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_opener::init());
    let app = app
        .invoke_handler(tauri::generate_handler![
            commands::state,
            commands::clipboard,
            commands::sources,
            commands::list,
            commands::get,
            commands::start,
            commands::import_files,
            commands::cancel_import,
            commands::stop,
            commands::pause,
            commands::set_source,
            commands::set_target,
            commands::set_title,
            commands::name_speaker,
            commands::merge_speakers,
            commands::move_segment,
            commands::edit_segment,
            commands::edit_summary,
            commands::summarize,
            commands::cancel_summary,
            commands::export,
            commands::reveal,
            commands::trash,
            commands::audio,
            commands::save_settings,
            commands::set_key,
            commands::list_models,
            commands::test_model,
            commands::claude_login,
            commands::download_model,
            commands::cancel_download,
            commands::remove_model,
            commands::open_link,
            commands::quit,
            update::check_update,
            update::open_update,
            #[cfg(not(target_os = "android"))]
            update::install_update,
            #[cfg(not(target_os = "android"))]
            update::cancel_update,
            #[cfg(target_os = "android")]
            phone::pick,
            #[cfg(target_os = "android")]
            phone::send,
            #[cfg(target_os = "android")]
            phone::look,
            #[cfg(target_os = "android")]
            phone::insets,
            #[cfg(target_os = "android")]
            phone::leave,
            #[cfg(target_os = "android")]
            phone::licenses,
        ])
        .on_window_event(|w, e| {
            if let WindowEvent::CloseRequested { api, .. } = e {
                let st = w.state::<State>();
                // the page asks first when something is being recorded
                if !st.quitting.load(Ordering::Relaxed) && !st.engine.active().is_empty() {
                    api.prevent_close();
                    let _ = w.emit("closing", ());
                }
            }
        })
        .setup(setup)
        .build(tauri::generate_context!())
        .expect("the app could not start");
    app.run(|app, e| {
        // also reached through Cmd-Q and system shutdown: the audio is closed properly either way
        if let tauri::RunEvent::Exit = e
            && let Some(st) = app.try_state::<State>()
        {
            st.engine.shut_down();
        }
    });
}
