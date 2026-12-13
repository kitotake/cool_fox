//! The cache folder: size, and a deliberately conservative "clear".
//! Only the children of the resolved cache directory are removed, never the directory itself,
//! and only after safety checks that protect saves (data dir), the game, the checkout and
//! well-known user folders.

use std::path::{Path, PathBuf};

use serde::Serialize;

use crate::error::{CoreError, IoContext, Result};
use crate::util::{is_within, normalize};

#[derive(Debug, Clone, Serialize)]
pub struct CacheInfo {
    pub dir: Option<PathBuf>,
    pub exists: bool,
    pub size_bytes: Option<u64>,
}

/// Total size of regular files below `dir` (symlinks are not followed).
pub fn dir_size(dir: &Path) -> std::io::Result<u64> {
    let mut total = 0;
    let mut stack = vec![dir.to_path_buf()];
    while let Some(d) = stack.pop() {
        for entry in std::fs::read_dir(&d)? {
            let entry = entry?;
            let meta = std::fs::symlink_metadata(entry.path())?;
            if meta.is_dir() {
                stack.push(entry.path());
            } else if meta.is_file() {
                total += meta.len();
            }
        }
    }
    Ok(total)
}

pub fn cache_info(dir: Option<&Path>) -> CacheInfo {
    match dir {
        None => CacheInfo { dir: None, exists: false, size_bytes: None },
        Some(d) => CacheInfo { dir: Some(d.to_path_buf()), exists: d.is_dir(), size_bytes: d.is_dir().then(|| dir_size(d).ok()).flatten() },
    }
}

/// Everything that must stay out of the way of a delete.
pub struct Protected<'a> {
    pub repo_root: Option<&'a Path>,
    pub data_dir: Option<&'a Path>,
    pub game_dir: Option<&'a Path>,
    pub user_dirs: Vec<PathBuf>,
}

/// Folders a clear must never empty, nor contain: the profile and its well-known folders, the
/// program and system folders. `get` reads one environment variable.
pub fn well_known_user_dirs(get: impl Fn(&str) -> Option<String>) -> Vec<PathBuf> {
    const WHOLE: [&str; 9] = ["USERPROFILE", "HOME", "LOCALAPPDATA", "APPDATA", "ProgramFiles", "ProgramFiles(x86)", "ProgramData", "PUBLIC", "SystemRoot"];
    const IN_PROFILE: [&str; 8] = ["Desktop", "Documents", "Downloads", "Music", "Pictures", "Videos", "OneDrive", "Saved Games"];
    let mut dirs: Vec<PathBuf> = WHOLE.iter().filter_map(|k| get(k)).map(PathBuf::from).collect();
    for home in ["USERPROFILE", "HOME"].iter().filter_map(|k| get(k)).map(PathBuf::from) {
        dirs.extend(IN_PROFILE.iter().map(|d| home.join(d)));
    }
    dirs
}

pub fn ensure_clearable(cache: &Path, p: &Protected) -> Result<()> {
    let cache = normalize(cache);
    if cache.components().count() < 4 || cache.parent().is_none() {
        return Err(CoreError::Unsafe(format!("{} is too close to a drive root", cache.display())));
    }
    for u in &p.user_dirs {
        if is_within(u, &cache) {
            return Err(CoreError::Unsafe(format!("{} is, or contains, a user folder ({})", cache.display(), u.display())));
        }
    }
    let nested = |inner: Option<&Path>| inner.map(|i| is_within(i, &cache)).unwrap_or(false);
    if nested(p.data_dir) {
        return Err(CoreError::Unsafe("the save-data folder is inside the cache folder; clearing would delete saves".into()));
    }
    if nested(p.game_dir) {
        return Err(CoreError::Unsafe("the game folder is inside the cache folder".into()));
    }
    if p.game_dir.map(|g| is_within(&cache, g)).unwrap_or(false) {
        return Err(CoreError::Unsafe("the cache folder is inside the game folder".into()));
    }
    if p.repo_root.map(|r| is_within(&cache, r) || is_within(r, &cache)).unwrap_or(false) {
        return Err(CoreError::Unsafe("the cache folder overlaps the CoolFox folder".into()));
    }
    Ok(())
}

/// `path` as the filesystem has it: symlinks and junctions resolved, and the `\\?\` prefix that Windows puts
/// on a resolved path taken off, so that it compares with the paths the environment gives. A path that
/// cannot be resolved (it does not exist) stays as it was written.
fn resolved(path: &Path) -> PathBuf {
    let Ok(real) = std::fs::canonicalize(path) else { return normalize(path) };
    let text = real.to_string_lossy();
    if let Some(rest) = text.strip_prefix(r"\\?\UNC\") {
        return PathBuf::from(format!(r"\\{rest}"));
    }
    match text.strip_prefix(r"\\?\") {
        Some(rest) => PathBuf::from(rest),
        None => real,
    }
}

/// [`ensure_clearable`] again, on the folders as they resolve. The first check is on paths as written, and a
/// link in the cache path (a junction to another drive is a common way to move a cache) makes the folder that
/// is emptied another one than the folder that was checked: a link to Documents passed it.
fn ensure_resolved_clearable(cache: &Path, p: &Protected) -> Result<()> {
    let real_cache = resolved(cache);
    let (repo, data, game) = (p.repo_root.map(resolved), p.data_dir.map(resolved), p.game_dir.map(resolved));
    let user_dirs = p.user_dirs.iter().map(|d| resolved(d)).collect();
    let real = Protected { repo_root: repo.as_deref(), data_dir: data.as_deref(), game_dir: game.as_deref(), user_dirs };
    let same = is_within(&real_cache, cache) && is_within(cache, &real_cache);
    ensure_clearable(&real_cache, &real).map_err(|e| match e {
        CoreError::Unsafe(why) if !same => CoreError::Unsafe(format!("{} is a link to {}: {why}", cache.display(), real_cache.display())),
        other => other,
    })
}

/// Removes the cache's contents; returns the bytes freed.
pub fn clear_cache(cache: &Path, p: &Protected) -> Result<u64> {
    ensure_clearable(cache, p)?;
    if !cache.is_dir() {
        return Ok(0);
    }
    ensure_resolved_clearable(cache, p)?;
    let before = dir_size(cache).ctx(format!("measuring {}", cache.display()))?;
    for entry in std::fs::read_dir(cache).ctx(format!("reading {}", cache.display()))? {
        let entry = entry.ctx("reading a cache entry")?;
        let path = entry.path();
        let meta = std::fs::symlink_metadata(&path).ctx(format!("inspecting {}", path.display()))?;
        // A symlink/junction is removed as a link; its target is never touched.
        if meta.is_dir() && !meta.file_type().is_symlink() {
            std::fs::remove_dir_all(&path).ctx(format!("removing {}", path.display()))?;
        } else {
            std::fs::remove_file(&path).ctx(format!("removing {}", path.display()))?;
        }
    }
    Ok(before)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::env::{EnvSource, MapEnv};
    use crate::util::testutil::TempDir;

    fn prot<'a>(data: Option<&'a Path>) -> Protected<'a> {
        Protected { repo_root: None, data_dir: data, game_dir: None, user_dirs: vec![] }
    }

    #[cfg(unix)]
    fn link_dir(target: &Path, link: &Path) -> std::io::Result<()> {
        std::os::unix::fs::symlink(target, link)
    }

    #[cfg(windows)]
    fn link_dir(target: &Path, link: &Path) -> std::io::Result<()> {
        let output = std::process::Command::new("powershell.exe")
            .args([
                "-NoProfile",
                "-NonInteractive",
                "-Command",
                "$ErrorActionPreference='Stop'; New-Item -ItemType Junction -Path $env:CF_LINK -Target $env:CF_TARGET | Out-Null",
            ])
            .env("CF_LINK", link)
            .env("CF_TARGET", target)
            .output()?;
        if output.status.success() {
            Ok(())
        } else {
            let detail = format!(
                "{}{}",
                String::from_utf8_lossy(&output.stdout),
                String::from_utf8_lossy(&output.stderr)
            );
            Err(std::io::Error::other(detail))
        }
    }

    #[test]
    fn measures_and_clears_contents_but_keeps_the_folder() {
        let t = TempDir::new();
        t.file("cache/pipelines/known-pipelines.bin", "12345");
        t.file("cache/shaders/a.bin", "123");
        let cache = t.path().join("cache");
        assert_eq!(cache_info(Some(&cache)).size_bytes, Some(8));
        assert_eq!(clear_cache(&cache, &prot(None)).unwrap(), 8);
        assert!(cache.is_dir());
        assert_eq!(dir_size(&cache).unwrap(), 0);
    }

    #[test]
    fn refuses_when_saves_live_inside_the_cache() {
        let t = TempDir::new();
        t.file("cache/data/save.dat", "s");
        let data = t.path().join("cache/data");
        assert!(clear_cache(&t.path().join("cache"), &prot(Some(&data))).is_err());
        assert!(data.join("save.dat").exists());
    }

    #[test]
    fn refuses_user_folders_and_shallow_paths() {
        let t = TempDir::new();
        let cache = t.path().join("a/b/cache");
        std::fs::create_dir_all(&cache).unwrap();
        let p = Protected { repo_root: None, data_dir: None, game_dir: None, user_dirs: vec![cache.join("Documents")] };
        assert!(ensure_clearable(&cache, &p).is_err());
        assert!(ensure_clearable(Path::new("/"), &prot(None)).is_err());
        assert!(ensure_clearable(Path::new("/home"), &prot(None)).is_err());
    }

    #[test]
    fn well_known_folders_are_protected_themselves_and_not_only_their_parents() {
        let env = MapEnv::default().with("USERPROFILE", "/u/ahmed").with("LOCALAPPDATA", "/u/ahmed/AppData/Local");
        let p = Protected { repo_root: None, data_dir: None, game_dir: None, user_dirs: well_known_user_dirs(|k| env.get(k)) };
        for folder in ["Documents", "Desktop", "Downloads", "Pictures", "Videos", "Music"] {
            assert!(ensure_clearable(&Path::new("/u/ahmed").join(folder), &p).is_err(), "{folder}");
        }
        assert!(ensure_clearable(Path::new("/u/ahmed/AppData/Local"), &p).is_err());
        assert!(ensure_clearable(Path::new("/u/ahmed/AppData/Local/VIctory/cache"), &p).is_ok());
        assert!(ensure_clearable(Path::new("/u/ahmed/Documents/VIctory/cache"), &p).is_ok());
    }

    /// The cache path is a link to a folder the clear must not empty: the path as written is fine, the folder
    /// it leads to is not.
    #[cfg(any(unix, windows))]
    #[test]
    fn a_link_to_a_protected_folder_is_not_cleared() {
        let t = TempDir::new();
        t.file("profile/Documents/thesis.txt", "precious");
        std::fs::create_dir_all(t.path().join("local")).unwrap();
        link_dir(&t.path().join("profile/Documents"), &t.path().join("local/cache")).unwrap();
        let p = Protected { repo_root: None, data_dir: None, game_dir: None, user_dirs: vec![t.path().join("profile/Documents")] };
        let err = clear_cache(&t.path().join("local/cache"), &p).unwrap_err();
        assert!(matches!(err, CoreError::Unsafe(_)), "{err:?}");
        assert!(t.path().join("profile/Documents/thesis.txt").exists(), "the folder behind the link was emptied");
    }

    /// The link is higher up the cache path, not the cache folder itself.
    #[cfg(any(unix, windows))]
    #[test]
    fn a_link_above_the_cache_to_a_protected_folder_is_not_cleared() {
        let t = TempDir::new();
        t.file("profile/Documents/thesis.txt", "precious");
        std::fs::create_dir_all(t.path().join("local")).unwrap();
        link_dir(&t.path().join("profile"), &t.path().join("local/p")).unwrap();
        let p = Protected { repo_root: None, data_dir: None, game_dir: None, user_dirs: vec![t.path().join("profile/Documents")] };
        assert!(clear_cache(&t.path().join("local/p/Documents"), &p).is_err());
        assert!(t.path().join("profile/Documents/thesis.txt").exists());
    }

    /// A cache moved elsewhere behind a link is still a cache: it is emptied through the link, and the link stays.
    #[cfg(any(unix, windows))]
    #[test]
    fn a_link_to_an_ordinary_folder_is_cleared_through_the_link() {
        let t = TempDir::new();
        t.file("moved/pipelines/known-pipelines.bin", "12345");
        std::fs::create_dir_all(t.path().join("local")).unwrap();
        link_dir(&t.path().join("moved"), &t.path().join("local/cache")).unwrap();
        let p = Protected { repo_root: None, data_dir: None, game_dir: None, user_dirs: vec![t.path().join("profile")] };
        assert_eq!(clear_cache(&t.path().join("local/cache"), &p).unwrap(), 5);
        assert!(t.path().join("moved").is_dir());
        assert!(!t.path().join("moved/pipelines").exists());
        assert_eq!(
            std::fs::canonicalize(t.path().join("local/cache")).unwrap(),
            std::fs::canonicalize(t.path().join("moved")).unwrap()
        );
    }

    #[test]
    fn refuses_overlap_with_game_or_checkout() {
        let t = TempDir::new();
        let cache = t.path().join("x/y/cache");
        std::fs::create_dir_all(&cache).unwrap();
        let game = cache.join("game");
        let p = Protected { repo_root: None, data_dir: None, game_dir: Some(&game), user_dirs: vec![] };
        assert!(ensure_clearable(&cache, &p).is_err());
        let p = Protected { repo_root: Some(&cache), data_dir: None, game_dir: None, user_dirs: vec![] };
        assert!(ensure_clearable(&cache, &p).is_err());
    }

    #[test]
    fn missing_cache_is_zero_bytes() {
        let t = TempDir::new();
        assert_eq!(clear_cache(&t.path().join("p/q/r/none"), &prot(None)).unwrap(), 0);
        assert!(!cache_info(Some(&t.path().join("none"))).exists);
    }
}
