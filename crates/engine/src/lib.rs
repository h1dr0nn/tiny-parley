//! Recording, recognition, speaker, translation and summary engine. No UI dependencies.
pub mod asr;
pub mod audio;
mod awake;
pub mod diar;
pub mod download;
pub mod export;
pub mod llama;
pub mod llm;
pub mod recorder;
pub mod store;
pub mod summary;
pub mod translate;

/// Rate of all audio the models hear.
pub const SR: usize = 16_000;
