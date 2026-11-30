//! `victory.toml`, parsed with the same strictness as VIctory itself
//! (`crates/victory-core/src/config.rs` uses `deny_unknown_fields`), so a file the launcher
//! accepts is a file `victory.exe` accepts.

use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::error::{CoreError, IoContext, Result};

#[derive(Debug, Clone, Default, PartialEq, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct VictoryToml {
    #[serde(default)]
    pub paths: TomlPaths,
    #[serde(default)]
    pub graphics: TomlGraphics,
}

#[derive(Debug, Clone, Default, PartialEq, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct TomlPaths {
    pub game_dir: Option<PathBuf>,
    pub cache_dir: Option<PathBuf>,
    pub data_dir: Option<PathBuf>,
    #[serde(default)]
    pub test_titles: Vec<PathBuf>,
}

#[derive(Debug, Clone, Default, PartialEq, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct TomlGraphics {
    /// "series-s" or "series-x".
    pub console: Option<String>,
    pub window_width: Option<u32>,
    pub window_height: Option<u32>,
    pub shader_loop_limit: Option<u32>,
    pub fps: Option<u32>,
    pub gpu_timing: Option<bool>,
}

impl VictoryToml {
    pub fn parse(text: &str) -> Result<Self> {
        let parsed: VictoryToml = toml::from_str(text).map_err(|e| CoreError::Config(e.to_string()))?;
        match parsed.graphics.console.as_deref() {
            None | Some("series-s") | Some("series-x") => Ok(parsed),
            Some(other) => Err(CoreError::Config(format!(
                "graphics.console must be \"series-s\" or \"series-x\", found \"{other}\""
            ))),
        }
    }

    pub fn load(path: &Path) -> Result<Self> {
        let text = std::fs::read_to_string(path).ctx(format!("reading {}", path.display()))?;
        Self::parse(&text)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_the_repository_example() {
        let t = VictoryToml::parse(
            "[paths]\ngame_dir = 'D:\\victory-data\\game'\ntest_titles = []\n[graphics]\nconsole = 'series-s'\n",
        )
        .unwrap();
        assert_eq!(t.paths.game_dir.unwrap(), PathBuf::from("D:\\victory-data\\game"));
        assert_eq!(t.graphics.console.as_deref(), Some("series-s"));
    }
    #[test]
    fn empty_file_is_valid() {
        assert_eq!(VictoryToml::parse("").unwrap(), VictoryToml::default());
    }
    #[test]
    fn unknown_keys_are_rejected_like_victory_does() {
        assert!(VictoryToml::parse("[paths]\nbogus = 1\n").is_err());
        assert!(VictoryToml::parse("[nope]\n").is_err());
    }
    #[test]
    fn bad_console_is_rejected() {
        assert!(VictoryToml::parse("[graphics]\nconsole = 'switch'\n").is_err());
    }
}
