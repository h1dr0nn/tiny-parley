//! What the user chose, in a JSON file. API keys are not in it: they are in the system's credential store.

use engine::{asr::Lang, llm::Provider};
use serde::{Deserialize, Serialize};
use std::{
    collections::HashMap,
    fs,
    path::{Path, PathBuf},
};

#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Theme {
    #[default]
    Auto,
    Light,
    Dark,
}

/// How a running translation is shown.
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum TranslationView {
    /// One pane for each language.
    #[default]
    Two,
    /// One pane, all of it in the language translated to.
    One,
    /// What was said, with its translation next to it.
    Beside,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct Settings {
    /// Language of the interface. English until the user picks another.
    pub ui: Option<Lang>,
    pub theme: Theme,
    pub translation_view: TranslationView,
    /// None: "Tiny Parley" in the Documents folder.
    pub folder: Option<PathBuf>,
    pub provider: Option<Provider>,
    /// Last model used with each provider.
    pub models: HashMap<Provider, String>,
    pub base_url: String,
    pub manual_summary: bool,
    /// None: the language most of the conversation was in. Has nothing to do with the interface.
    pub summary_lang: Option<Lang>,
    /// Extra instructions sent with every summary.
    pub instructions: String,
    pub terms: Vec<String>,
    /// The first-run pages were seen.
    pub welcomed: bool,
}

impl Settings {
    pub fn load(path: &Path) -> Self {
        match fs::read(path) {
            Ok(b) => serde_json::from_slice(&b).unwrap_or_else(|e| {
                log::warn!("settings: {e}");
                Self::default()
            }),
            Err(_) => Self::default(),
        }
    }

    pub fn save(&self, path: &Path) -> anyhow::Result<()> {
        let tmp = path.with_extension("tmp");
        fs::create_dir_all(path.parent().unwrap())?;
        fs::write(&tmp, serde_json::to_vec_pretty(self)?)?;
        Ok(fs::rename(tmp, path)?)
    }

    pub fn lang(&self) -> Lang {
        self.ui.unwrap_or(Lang::En)
    }
}

#[cfg(target_os = "android")]
fn name(p: Provider) -> anyhow::Result<String> {
    Ok(serde_json::to_value(p)?.as_str().unwrap_or_default().to_string())
}

#[cfg(target_os = "android")]
pub fn key(p: Provider) -> String {
    let read = || engine::android::call("key", &[&name(p)?]);
    read().inspect_err(|e| log::error!("key: {e:#}")).ok().flatten().unwrap_or_default()
}

#[cfg(target_os = "android")]
pub fn set_key(p: Provider, key: &str) -> anyhow::Result<()> {
    engine::android::call("setKey", &[&name(p)?, key.trim()]).map(drop)
}

#[cfg(not(target_os = "android"))]
fn entry(p: Provider) -> anyhow::Result<keyring::Entry> {
    let name = serde_json::to_value(p)?;
    Ok(keyring::Entry::new("Tiny Parley", name.as_str().unwrap())?)
}

#[cfg(not(target_os = "android"))]
pub fn key(p: Provider) -> String {
    entry(p).and_then(|e| Ok(e.get_password()?)).unwrap_or_default()
}

#[cfg(not(target_os = "android"))]
pub fn set_key(p: Provider, key: &str) -> anyhow::Result<()> {
    let e = entry(p)?;
    if key.trim().is_empty() {
        match e.delete_credential() {
            Ok(()) | Err(keyring::Error::NoEntry) => Ok(()),
            Err(e) => Err(e.into()),
        }
    } else {
        Ok(e.set_password(key.trim())?)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_damaged_or_older_file_does_not_stop_the_app() {
        let d = std::env::temp_dir().join(format!("tiny-parley-settings-{}", std::process::id()));
        let p = d.join("settings.json");
        assert_eq!(Settings::load(&p).theme, Theme::Auto);
        assert_eq!(Settings::load(&p).lang(), Lang::En);
        let mut s = Settings { provider: Some(Provider::ClaudeCode), ..Default::default() };
        s.models.insert(Provider::OpenAi, "m".into());
        s.save(&p).unwrap();
        let r = Settings::load(&p);
        assert_eq!(r.models[&Provider::OpenAi], "m");
        fs::write(&p, "{\"theme\":\"dark\",\"gone\":1}").unwrap();
        assert_eq!(Settings::load(&p).theme, Theme::Dark);
        fs::write(&p, "{").unwrap();
        assert_eq!(Settings::load(&p).theme, Theme::Auto);
        fs::remove_dir_all(d).unwrap();
    }
}
