//! Launcher settings and game profiles, persisted as `config.json`.
//! Saved atomically (temp file + rename). A corrupt file is kept as `config.json.corrupt-<time>`
//! and salvaged field by field: a minor error never wipes the whole configuration.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::error::{CoreError, IoContext, Result};
use crate::preset::PresetOptions;
use crate::util::now_unix;

pub const SCHEMA_VERSION: u32 = 1;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "kebab-case")]
pub enum Theme {
    #[default]
    OledBlack,
    White,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct LauncherSettings {
    pub theme: Theme,
    pub start_with_windows: bool,
    pub minimize_to_tray: bool,
    pub close_launcher_after_game_starts: bool,
    pub confirm_before_clearing_cache: bool,
    /// The CoolFox checkout. `None` = not configured yet.
    pub coolfox_root: Option<PathBuf>,
    /// Overrides for VICTORY_CACHE_DIR / VICTORY_DATA_DIR (applied to every launch).
    pub cache_dir: Option<PathBuf>,
    pub data_dir: Option<PathBuf>,
    pub selected_game: Option<String>,
}

impl Default for LauncherSettings {
    fn default() -> Self {
        Self {
            theme: Theme::default(),
            start_with_windows: false,
            minimize_to_tray: false,
            close_launcher_after_game_starts: false,
            confirm_before_clearing_cache: true,
            coolfox_root: None,
            cache_dir: None,
            data_dir: None,
            selected_game: None,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Default)]
#[serde(default)]
pub struct GameProfile {
    pub id: String,
    pub name: String,
    pub executable: PathBuf,
    pub directory: PathBuf,
    /// A preset id (see `preset::PRESET_IDS`). `None` = use the recommendation.
    pub coolfox_profile: Option<String>,
    /// Passed to the title after `--`, one argv entry each (never through a shell).
    pub arguments: Vec<String>,
    /// Extra environment (VICTORY_* or RUST_LOG only; validated by `validate_env_key`).
    pub environment: BTreeMap<String, String>,
    pub settings: GameSettings,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Default)]
#[serde(default)]
pub struct GameSettings {
    pub preset_options: PresetOptions,
}

/// Only VIctory's own switches may be injected by a configuration file; PATH, COMSPEC and the
/// like never can.
pub fn validate_env_key(key: &str) -> Result<()> {
    let ok_chars = !key.is_empty() && key.chars().all(|c| c.is_ascii_uppercase() || c.is_ascii_digit() || c == '_');
    if ok_chars && (key.starts_with("VICTORY_") || key == "RUST_LOG") {
        Ok(())
    } else {
        Err(CoreError::Unsafe(format!("environment variable \"{key}\" is not allowed (only VICTORY_* and RUST_LOG)")))
    }
}

impl GameProfile {
    pub fn validate(&self) -> Result<()> {
        if self.id.is_empty() || self.name.trim().is_empty() {
            return Err(CoreError::Validation("a game needs an id and a name".into()));
        }
        for k in self.environment.keys() {
            validate_env_key(k)?;
        }
        if self.arguments.iter().any(|a| a.contains('\0')) {
            return Err(CoreError::Validation("arguments cannot contain NUL".into()));
        }
        Ok(())
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct AppConfig {
    pub schema_version: u32,
    pub settings: LauncherSettings,
    pub games: Vec<GameProfile>,
}

impl Default for AppConfig {
    fn default() -> Self {
        Self { schema_version: SCHEMA_VERSION, settings: LauncherSettings::default(), games: vec![] }
    }
}

#[derive(Debug, Default)]
pub struct LoadReport {
    pub recovered_from: Option<PathBuf>,
    pub warnings: Vec<String>,
}

pub struct ConfigStore {
    path: PathBuf,
}

impl ConfigStore {
    pub fn new(path: PathBuf) -> Self {
        Self { path }
    }

    pub fn path(&self) -> &Path {
        &self.path
    }

    pub fn load(&self) -> (AppConfig, LoadReport) {
        let mut report = LoadReport::default();
        let text = match std::fs::read_to_string(&self.path) {
            Ok(t) => t,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => return (AppConfig::default(), report),
            Err(e) => {
                report.warnings.push(format!("could not read {}: {e}; using defaults", self.path.display()));
                return (AppConfig::default(), report);
            }
        };
        match serde_json::from_str::<serde_json::Value>(&text) {
            Err(e) => {
                report.recovered_from = self.quarantine();
                report.warnings.push(format!("config.json was not valid JSON ({e}); a backup was kept and defaults are used"));
                (AppConfig::default(), report)
            }
            Ok(value) => {
                let cfg = salvage(value, &mut report);
                (cfg, report)
            }
        }
    }

    fn quarantine(&self) -> Option<PathBuf> {
        let name = format!("{}.corrupt-{}", self.path.file_name()?.to_string_lossy(), now_unix());
        let dest = self.path.with_file_name(name);
        std::fs::rename(&self.path, &dest).ok().map(|_| dest)
    }

    pub fn save(&self, cfg: &AppConfig) -> Result<()> {
        if let Some(dir) = self.path.parent() {
            std::fs::create_dir_all(dir).ctx(format!("creating {}", dir.display()))?;
        }
        let json = serde_json::to_string_pretty(cfg).map_err(|e| CoreError::Config(e.to_string()))?;
        let tmp = self.path.with_extension("json.tmp");
        std::fs::write(&tmp, json).ctx(format!("writing {}", tmp.display()))?;
        std::fs::rename(&tmp, &self.path).ctx(format!("replacing {}", self.path.display()))
    }
}

/// Valid JSON, possibly with wrong pieces: keep every piece that parses.
fn salvage(value: serde_json::Value, report: &mut LoadReport) -> AppConfig {
    let mut cfg = AppConfig::default();
    let Some(obj) = value.as_object() else {
        report.warnings.push("config.json is not an object; defaults are used".into());
        return cfg;
    };
    if let Some(s) = obj.get("settings") {
        match serde_json::from_value::<LauncherSettings>(s.clone()) {
            Ok(s) => cfg.settings = s,
            Err(e) => report.warnings.push(format!("settings ignored ({e})")),
        }
    }
    if let Some(games) = obj.get("games").and_then(|g| g.as_array()) {
        for (i, g) in games.iter().enumerate() {
            match serde_json::from_value::<GameProfile>(g.clone()) {
                Ok(p) if p.validate().is_ok() => cfg.games.push(p),
                Ok(p) => report.warnings.push(format!("game #{i} \"{}\" skipped: invalid", p.name)),
                Err(e) => report.warnings.push(format!("game #{i} skipped ({e})")),
            }
        }
    }
    cfg
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::util::testutil::TempDir;

    fn store(t: &TempDir) -> ConfigStore {
        ConfigStore::new(t.path().join("config.json"))
    }

    #[test]
    fn missing_file_gives_defaults() {
        let t = TempDir::new();
        let (cfg, rep) = store(&t).load();
        assert_eq!(cfg, AppConfig::default());
        assert!(rep.warnings.is_empty());
    }

    #[test]
    fn save_and_load_roundtrip() {
        let t = TempDir::new();
        let s = store(&t);
        let mut cfg = AppConfig::default();
        cfg.settings.theme = Theme::White;
        cfg.games.push(GameProfile { id: "g".into(), name: "G".into(), executable: "D:/g/game_scarlett_master.exe".into(), ..Default::default() });
        s.save(&cfg).unwrap();
        assert_eq!(s.load().0, cfg);
    }

    #[test]
    fn corrupt_json_is_quarantined_not_lost() {
        let t = TempDir::new();
        t.file("config.json", "{ not json");
        let (cfg, rep) = store(&t).load();
        assert_eq!(cfg, AppConfig::default());
        let backup = rep.recovered_from.expect("backup path");
        assert_eq!(std::fs::read_to_string(backup).unwrap(), "{ not json");
        assert!(!t.path().join("config.json").exists());
    }

    #[test]
    fn one_bad_game_does_not_drop_the_others_or_the_settings() {
        let t = TempDir::new();
        t.file("config.json", r#"{"settings":{"theme":"white"},"games":[{"id":"a","name":"A"},{"id":3},{"id":"b","name":"B","environment":{"PATH":"x"}}]}"#);
        let (cfg, rep) = store(&t).load();
        assert_eq!(cfg.settings.theme, Theme::White);
        assert_eq!(cfg.games.len(), 1);
        assert_eq!(cfg.games[0].id, "a");
        assert_eq!(rep.warnings.len(), 2);
    }

    #[test]
    fn unknown_and_missing_fields_are_tolerated() {
        let t = TempDir::new();
        t.file("config.json", r#"{"settings":{"future_option":1},"extra":true}"#);
        let (cfg, rep) = store(&t).load();
        assert_eq!(cfg.settings, LauncherSettings::default());
        assert!(rep.warnings.is_empty());
    }

    #[test]
    fn env_keys_are_restricted() {
        assert!(validate_env_key("VICTORY_PANEL").is_ok());
        assert!(validate_env_key("RUST_LOG").is_ok());
        assert!(validate_env_key("PATH").is_err());
        assert!(validate_env_key("COMSPEC").is_err());
        assert!(validate_env_key("victory_x").is_err());
        assert!(validate_env_key("VICTORY_A=B").is_err());
    }
}
