//! Thin Tauri shell: every command forwards to `coolfox_core::api::LauncherApi`.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use std::path::PathBuf;
use std::sync::Arc;

use coolfox_core::api::*;
use coolfox_core::cache::CacheInfo;
use coolfox_core::engine::{EngineConfig, LaunchStatus, StdRunner};
use coolfox_core::env::SystemEnv;
use coolfox_core::hardware::default_probe;
use coolfox_core::logs::LogEntry;
use coolfox_core::settings::{GameProfile, LauncherSettings};
use tauri::{Manager, State};

type Api<'a> = State<'a, Arc<LauncherApi>>;

#[tauri::command(async)]
fn get_system_info(api: Api, refresh: bool) -> SystemInfo { api.get_system_info(refresh) }
#[tauri::command(async)]
fn get_games(api: Api) -> Vec<GameView> { api.get_games() }
#[tauri::command(async)]
fn add_game(api: Api, path: String, name: Option<String>) -> ApiResult<GameProfile> { api.add_game(&PathBuf::from(path), name) }
#[tauri::command(async)]
fn remove_game(api: Api, id: String) -> ApiResult<()> { api.remove_game(&id) }
#[tauri::command(async)]
fn update_game(api: Api, game: GameProfile) -> ApiResult<GameProfile> { api.update_game(game) }
#[tauri::command(async)]
fn get_presets(api: Api) -> Vec<PresetView> { api.get_presets() }
#[tauri::command(async)]
fn get_recommended_preset(api: Api) -> coolfox_core::recommend::Recommendation { api.get_recommended_preset() }
#[tauri::command(async)]
fn run_diagnostics(api: Api, game_id: Option<String>) -> coolfox_core::diagnostics::DiagnosticsReport { api.run_diagnostics(game_id.as_deref()) }
#[tauri::command(async)]
fn get_status(api: Api) -> LaunchStatus { api.get_status() }
#[tauri::command(async)]
fn launch_game(api: Api, game_id: Option<String>, preset_id: Option<String>) -> ApiResult<LaunchStatus> { api.launch_game(game_id.as_deref(), preset_id.as_deref()) }
#[tauri::command(async)]
fn stop_game(api: Api) -> LaunchStatus { api.stop_game() }
#[tauri::command(async)]
fn get_logs(api: Api, after: u64) -> Vec<LogEntry> { api.get_logs(after) }
#[tauri::command(async)]
fn clear_logs(api: Api) { api.clear_logs() }
#[tauri::command(async)]
fn logs_as_text(api: Api) -> String { api.logs_as_text() }
#[tauri::command(async)]
fn get_cache_info(api: Api, game_id: Option<String>) -> ApiResult<CacheInfo> { api.get_cache_info(game_id.as_deref()) }
#[tauri::command(async)]
fn clear_cache(api: Api, game_id: Option<String>) -> ApiResult<u64> { api.clear_cache(game_id.as_deref()) }
#[tauri::command(async)]
fn get_settings(api: Api) -> LauncherSettings { api.get_settings() }
#[tauri::command(async)]
fn update_settings(api: Api, settings: LauncherSettings) -> ApiResult<LauncherSettings> { api.update_settings(settings) }

fn main() {
    tauri::Builder::default()
        .plugin(tauri_plugin_dialog::init())
        .setup(|app| {
            let app_dir = app.path().app_data_dir()?;
            let local = std::env::var_os("LOCALAPPDATA").map(PathBuf::from).unwrap_or_else(|| app_dir.clone());
            let api = LauncherApi::new(ApiDeps {
                env: Arc::new(SystemEnv),
                probe: Arc::from(default_probe()),
                runner: Arc::new(StdRunner),
                app_dir,
                engine: EngineConfig::new(local, std::env::temp_dir()),
            });
            app.manage(Arc::new(api));
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            get_system_info, get_games, add_game, remove_game, update_game, get_presets, get_recommended_preset,
            run_diagnostics, get_status, launch_game, stop_game, get_logs, clear_logs, logs_as_text, get_cache_info,
            clear_cache, get_settings, update_settings
        ])
        .run(tauri::generate_context!())
        .expect("error while running the CoolFox Launcher");
}
