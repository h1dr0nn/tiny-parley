//! Recording, recognition, speaker, translation and summary engine. No UI dependencies.
#[cfg(target_os = "android")]
pub mod android;
pub mod asr;
pub mod audio;
pub mod awake;
pub mod diar;
pub mod download;
pub mod export;
pub mod llama;
pub mod llm;
pub mod recorder;
pub mod store;
pub mod summary;
pub mod translate;
pub mod update;
mod work;

/// Rate of all audio the models hear.
pub const SR: usize = 16_000;

/// How to talk to servers on the internet: the system's TLS, or on Android the one built into the app.
fn tls() -> ureq::tls::TlsConfig {
    #[cfg(target_os = "android")]
    let provider = ureq::tls::TlsProvider::Rustls;
    #[cfg(not(target_os = "android"))]
    let provider = ureq::tls::TlsProvider::NativeTls;
    ureq::tls::TlsConfig::builder().provider(provider).build()
}
