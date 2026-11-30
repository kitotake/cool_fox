//! Finding a CoolFox checkout, `victory.exe` and the game. Nothing here writes anything.

use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::env::EnvSource;
use crate::error::{CoreError, Result};
use crate::util::{is_within, normalize};

/// The executable name the README requires.
pub const GAME_EXE_NAME: &str = "game_scarlett_master.exe";
/// Dump folder names `Play-VIctory.cmd` looks for next to the checkout.
pub const ADJACENT_DUMPS: [&str; 2] = ["GTA6.Xbox.v1.0.2.1", "gta6"];

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum BuildKind {
    Release,
    Diag,
}

impl BuildKind {
    pub fn dir(self) -> &'static str {
        match self {
            BuildKind::Release => "release",
            BuildKind::Diag => "diag",
        }
    }
}

/// Where a preset's script looks for `victory.exe`, in order.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum RunnerCandidate {
    /// `VICTORY_EXE`. When defined it is final: the scripts do not fall back past it.
    EnvVictoryExe,
    Build(BuildKind),
    /// A prebuilt exe sitting at the checkout root (`Play-VIctory.cmd` fallback).
    Prebuilt(String),
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct ResolvedRunner {
    pub path: PathBuf,
    pub origin: String,
}

/// A CoolFox checkout (the folder holding `Play-VIctory.cmd`, `scripts/`, `crates/`...).
#[derive(Debug, Clone, Serialize)]
pub struct CoolFoxInstall {
    pub root: PathBuf,
}

impl CoolFoxInstall {
    /// Accepts a folder only if it looks like CoolFox; never guesses.
    pub fn detect(root: &Path) -> Result<Self> {
        let markers = ["Play-VIctory.cmd", "scripts/play.ps1", "victory.example.toml"];
        let found = markers.iter().filter(|m| root.join(m).is_file()).count();
        if !root.is_dir() {
            return Err(CoreError::NotFound(format!("{} is not a folder", root.display())));
        }
        if found == 0 {
            return Err(CoreError::NotFound(format!(
                "{} does not look like a CoolFox checkout (no Play-VIctory.cmd, scripts/play.ps1 or victory.example.toml)",
                root.display()
            )));
        }
        Ok(CoolFoxInstall { root: normalize(root) })
    }

    pub fn script(&self, rel: &str) -> PathBuf {
        self.root.join(rel)
    }

    pub fn target_exe(&self, kind: BuildKind) -> PathBuf {
        self.root.join("target").join(kind.dir()).join("victory.exe")
    }

    pub fn debugs_dir(&self) -> PathBuf {
        self.root.join("debugs")
    }

    /// `VICTORY_CONFIG` if set, else `<root>/victory.toml` (VIctory reads `./victory.toml`
    /// and the launcher runs it from the checkout).
    pub fn config_file(&self, env: &dyn EnvSource) -> (PathBuf, bool) {
        match env.get("VICTORY_CONFIG") {
            Some(p) => (PathBuf::from(p), true),
            None => (self.root.join("victory.toml"), false),
        }
    }

    /// Mirrors the scripts: the first candidate that exists wins.
    pub fn resolve_runner(
        &self,
        env: &dyn EnvSource,
        candidates: &[RunnerCandidate],
    ) -> std::result::Result<ResolvedRunner, Vec<PathBuf>> {
        let mut tried = Vec::new();
        for c in candidates {
            let (path, origin) = match c {
                RunnerCandidate::EnvVictoryExe => match env.get("VICTORY_EXE") {
                    Some(p) => {
                        let p = PathBuf::from(p);
                        return if p.is_file() {
                            Ok(ResolvedRunner { path: p, origin: "VICTORY_EXE".into() })
                        } else {
                            Err(vec![p])
                        };
                    }
                    None => continue,
                },
                RunnerCandidate::Build(k) => (self.target_exe(*k), format!("target/{} build", k.dir())),
                RunnerCandidate::Prebuilt(name) => (self.root.join(name), "prebuilt next to the launcher scripts".into()),
            };
            if path.is_file() {
                return Ok(ResolvedRunner { path, origin });
            }
            tried.push(path);
        }
        Err(tried)
    }

    /// Dump folders `Play-VIctory.cmd` would find next to the checkout (suggestion only).
    pub fn adjacent_game_dirs(&self) -> Vec<PathBuf> {
        let Some(parent) = self.root.parent() else { return vec![] };
        ADJACENT_DUMPS
            .iter()
            .map(|n| parent.join(n))
            .filter(|d| d.join(GAME_EXE_NAME).is_file())
            .collect()
    }
}

/// VIctory refuses game-derived data inside its source tree; the launcher checks first.
pub fn ensure_outside_repo(path: &Path, repo_root: &Path) -> Result<()> {
    if is_within(path, repo_root) {
        Err(CoreError::Validation(format!(
            "{} is inside the CoolFox folder ({}); VIctory refuses that. Choose a folder outside it.",
            path.display(),
            repo_root.display()
        )))
    } else {
        Ok(())
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub enum GameExeCheck {
    Valid,
    Missing,
    NotAFile,
    WrongName { found: String },
}

/// The README: "The game executable must be `game_scarlett_master.exe`."
pub fn check_game_exe(exe: &Path) -> GameExeCheck {
    if !exe.exists() {
        return GameExeCheck::Missing;
    }
    if !exe.is_file() {
        return GameExeCheck::NotAFile;
    }
    let name = exe.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
    if name.eq_ignore_ascii_case(GAME_EXE_NAME) {
        GameExeCheck::Valid
    } else {
        GameExeCheck::WrongName { found: name }
    }
}

/// A user may pick the executable or its folder. Returns `(directory, executable)`.
pub fn locate_game(selection: &Path) -> Result<(PathBuf, PathBuf)> {
    if selection.is_dir() {
        let exe = selection.join(GAME_EXE_NAME);
        return if exe.is_file() {
            Ok((selection.to_path_buf(), exe))
        } else {
            Err(CoreError::NotFound(format!("{GAME_EXE_NAME} not found in {}", selection.display())))
        };
    }
    match check_game_exe(selection) {
        GameExeCheck::Valid => {
            let dir = selection.parent().map(Path::to_path_buf).unwrap_or_default();
            Ok((dir, selection.to_path_buf()))
        }
        GameExeCheck::Missing => Err(CoreError::NotFound(format!("{} does not exist", selection.display()))),
        GameExeCheck::NotAFile => Err(CoreError::Validation(format!("{} is not a file", selection.display()))),
        GameExeCheck::WrongName { found } => Err(CoreError::Validation(format!(
            "CoolFox needs {GAME_EXE_NAME}, but this file is called {found}"
        ))),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::env::MapEnv;
    use crate::util::testutil::TempDir;

    fn checkout() -> TempDir {
        let t = TempDir::new();
        t.file("Play-VIctory.cmd", "@echo off");
        t
    }

    #[test]
    fn detect_requires_markers() {
        let empty = TempDir::new();
        assert!(CoolFoxInstall::detect(empty.path()).is_err());
        assert!(CoolFoxInstall::detect(checkout().path()).is_ok());
    }

    #[test]
    fn runner_order_release_then_prebuilt() {
        let t = checkout();
        let i = CoolFoxInstall::detect(t.path()).unwrap();
        let c = [
            RunnerCandidate::EnvVictoryExe,
            RunnerCandidate::Build(BuildKind::Release),
            RunnerCandidate::Prebuilt("victory-3d-rtx-pareto-residency.exe".into()),
        ];
        assert!(i.resolve_runner(&MapEnv::default(), &c).is_err());
        t.file("victory-3d-rtx-pareto-residency.exe", "x");
        let r = i.resolve_runner(&MapEnv::default(), &c).unwrap();
        assert!(r.path.ends_with("victory-3d-rtx-pareto-residency.exe"));
        t.file("target/release/victory.exe", "x");
        let r = i.resolve_runner(&MapEnv::default(), &c).unwrap();
        assert!(r.path.ends_with("victory.exe"));
    }

    #[test]
    fn victory_exe_env_is_final() {
        let t = checkout();
        t.file("target/release/victory.exe", "x");
        let i = CoolFoxInstall::detect(t.path()).unwrap();
        let env = MapEnv::default().with("VICTORY_EXE", "/nope/victory.exe");
        let c = [RunnerCandidate::EnvVictoryExe, RunnerCandidate::Build(BuildKind::Release)];
        assert_eq!(i.resolve_runner(&env, &c).unwrap_err(), vec![PathBuf::from("/nope/victory.exe")]);
    }

    #[test]
    fn game_exe_checks() {
        let t = TempDir::new();
        let ok = t.file("g/game_scarlett_master.exe", "x");
        let bad = t.file("g/other.exe", "x");
        assert_eq!(check_game_exe(&ok), GameExeCheck::Valid);
        assert!(matches!(check_game_exe(&bad), GameExeCheck::WrongName { .. }));
        assert_eq!(check_game_exe(&t.path().join("zzz.exe")), GameExeCheck::Missing);
        assert_eq!(locate_game(&ok).unwrap().0, t.path().join("g"));
        assert_eq!(locate_game(&t.path().join("g")).unwrap().1, ok);
        assert!(locate_game(&bad).is_err());
    }

    #[test]
    fn outside_repo_rule() {
        let repo = Path::new("/home/u/cool_fox");
        assert!(ensure_outside_repo(Path::new("/home/u/cool_fox/cache"), repo).is_err());
        assert!(ensure_outside_repo(Path::new("/home/u/cache"), repo).is_ok());
    }
}
