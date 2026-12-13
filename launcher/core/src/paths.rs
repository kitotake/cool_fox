//! Resolves the game/cache/data folders exactly like `victory-core`'s `Config::resolve`:
//! environment variable, then `victory.toml`, then the default under `%LOCALAPPDATA%\victory`.
//! It is applied to the FINAL child environment, so it reports what `victory.exe` will really use.

use std::path::{Path, PathBuf};

use serde::Serialize;

use crate::env::EnvSource;
use crate::victory_toml::VictoryToml;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum PathSource {
    Environment,
    ConfigFile,
    Default,
    Unset,
}

#[derive(Debug, Clone, Serialize)]
pub struct ResolvedPath {
    pub path: Option<PathBuf>,
    pub source: PathSource,
}

#[derive(Debug, Clone, Serialize)]
pub struct ResolvedPaths {
    pub game_dir: ResolvedPath,
    pub cache_dir: ResolvedPath,
    pub data_dir: ResolvedPath,
}

pub fn default_dir(local_app_data: &Path, name: &str) -> PathBuf {
    local_app_data.join("victory").join(name)
}

pub fn resolve_paths(env: &dyn EnvSource, toml: Option<&VictoryToml>, local_app_data: &Path) -> ResolvedPaths {
    let pick = |var: &str, file: Option<&PathBuf>, default: Option<PathBuf>| -> ResolvedPath {
        if let Some(v) = env.get(var) {
            return ResolvedPath { path: Some(PathBuf::from(v)), source: PathSource::Environment };
        }
        if let Some(f) = file {
            return ResolvedPath { path: Some(f.clone()), source: PathSource::ConfigFile };
        }
        match default {
            Some(d) => ResolvedPath { path: Some(d), source: PathSource::Default },
            None => ResolvedPath { path: None, source: PathSource::Unset },
        }
    };
    let p = toml.map(|t| &t.paths);
    ResolvedPaths {
        game_dir: pick("VICTORY_GAME_DIR", p.and_then(|p| p.game_dir.as_ref()), None),
        cache_dir: pick("VICTORY_CACHE_DIR", p.and_then(|p| p.cache_dir.as_ref()), Some(default_dir(local_app_data, "cache"))),
        data_dir: pick("VICTORY_DATA_DIR", p.and_then(|p| p.data_dir.as_ref()), Some(default_dir(local_app_data, "data"))),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::env::MapEnv;

    #[test]
    fn env_beats_file_beats_default() {
        let toml = VictoryToml::parse("[paths]\ncache_dir = '/file/cache'\n").unwrap();
        let lad = Path::new("/lad");
        let r = resolve_paths(&MapEnv::default(), Some(&toml), lad);
        assert_eq!(r.cache_dir.source, PathSource::ConfigFile);
        assert_eq!(r.data_dir.path.unwrap(), PathBuf::from("/lad/victory/data"));
        let env = MapEnv::default().with("VICTORY_CACHE_DIR", "/env/cache");
        let r = resolve_paths(&env, Some(&toml), lad);
        assert_eq!(r.cache_dir.path.unwrap(), PathBuf::from("/env/cache"));
        assert_eq!(r.cache_dir.source, PathSource::Environment);
    }
    #[test]
    fn game_dir_has_no_default() {
        let r = resolve_paths(&MapEnv::default(), None, Path::new("/lad"));
        assert_eq!(r.game_dir.source, PathSource::Unset);
    }
    #[test]
    fn empty_env_value_is_unset() {
        let env = MapEnv::default().with("VICTORY_GAME_DIR", "");
        assert!(resolve_paths(&env, None, Path::new("/l")).game_dir.path.is_none());
    }
}
