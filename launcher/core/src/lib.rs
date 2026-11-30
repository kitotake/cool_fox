//! CoolFox Launcher backend. No UI, no Tauri: everything the interface needs goes through
//! [`api::LauncherApi`]. See `launcher/README.md`.

pub mod api;
pub mod cache;
pub mod coolfox;
pub mod diagnostics;
pub mod engine;
pub mod env;
pub mod error;
pub mod hardware;
pub mod logs;
pub mod paths;
pub mod preset;
pub mod recommend;
pub mod settings;
pub mod util;
pub mod victory_toml;
