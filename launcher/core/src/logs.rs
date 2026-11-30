//! Log store shared by the launcher and the engine: a bounded in-memory ring (what the UI
//! reads), plus an optional launcher log file. CoolFox's own log files (`debugs\...`) are written
//! by the engine from the child's output; this store only mirrors them for display.

use std::collections::VecDeque;
use std::io::Write;
use std::path::PathBuf;
use std::sync::Mutex;

use serde::Serialize;

use crate::util::{format_utc, now_unix};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum LogLevel {
    Info,
    Warning,
    Error,
    Success,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum LogSource {
    Launcher,
    Coolfox,
}

#[derive(Debug, Clone, Serialize)]
pub struct LogEntry {
    pub id: u64,
    pub time: String,
    pub source: LogSource,
    pub level: LogLevel,
    pub text: String,
}

/// Best-effort level of a line written by victory.exe (tracing prints `WARN`/`ERROR`).
pub fn classify(line: &str) -> LogLevel {
    let up = line.to_ascii_uppercase();
    let has = |w: &str| up.split(|c: char| !c.is_ascii_alphanumeric()).any(|t| t == w);
    if has("ERROR") || has("PANICKED") || has("FATAL") {
        LogLevel::Error
    } else if has("WARN") || has("WARNING") {
        LogLevel::Warning
    } else {
        LogLevel::Info
    }
}

struct Inner {
    entries: VecDeque<LogEntry>,
    next_id: u64,
}

pub struct LogStore {
    inner: Mutex<Inner>,
    capacity: usize,
    file: Option<PathBuf>,
}

const MAX_FILE_BYTES: u64 = 5 * 1024 * 1024;

impl LogStore {
    pub fn new(capacity: usize, file: Option<PathBuf>) -> Self {
        Self { inner: Mutex::new(Inner { entries: VecDeque::new(), next_id: 1 }), capacity: capacity.max(1), file }
    }

    pub fn push(&self, source: LogSource, level: LogLevel, text: impl Into<String>) {
        let text = text.into();
        let time = format_utc(now_unix());
        let mut g = self.inner.lock().unwrap();
        let id = g.next_id;
        g.next_id += 1;
        if g.entries.len() == self.capacity {
            g.entries.pop_front();
        }
        if source == LogSource::Launcher {
            self.append_file(&time, level, &text);
        }
        g.entries.push_back(LogEntry { id, time, source, level, text });
    }

    pub fn launcher(&self, level: LogLevel, text: impl Into<String>) {
        self.push(LogSource::Launcher, level, text);
    }

    /// A line of victory.exe output; the level is read from the line.
    pub fn coolfox_line(&self, line: &str) {
        self.push(LogSource::Coolfox, classify(line), line.trim_end());
    }

    /// Entries with `id > after` (pass 0 for everything still held).
    pub fn entries_after(&self, after: u64) -> Vec<LogEntry> {
        self.inner.lock().unwrap().entries.iter().filter(|e| e.id > after).cloned().collect()
    }

    pub fn clear(&self) {
        self.inner.lock().unwrap().entries.clear();
    }

    pub fn as_text(&self) -> String {
        self.inner.lock().unwrap().entries.iter().map(|e| format!("{} [{:?}] {}", e.time, e.level, e.text)).collect::<Vec<_>>().join("\n")
    }

    fn append_file(&self, time: &str, level: LogLevel, text: &str) {
        let Some(path) = &self.file else { return };
        if let Some(dir) = path.parent() {
            let _ = std::fs::create_dir_all(dir);
        }
        if std::fs::metadata(path).map(|m| m.len() > MAX_FILE_BYTES).unwrap_or(false) {
            let _ = std::fs::rename(path, path.with_extension("log.old"));
        }
        if let Ok(mut f) = std::fs::OpenOptions::new().create(true).append(true).open(path) {
            let _ = writeln!(f, "{time} [{level:?}] {text}");
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::util::testutil::TempDir;

    #[test]
    fn classifies_tracing_style_lines() {
        assert_eq!(classify("2026-11-25T10:00:00Z  WARN victory_gpu: dropped draws"), LogLevel::Warning);
        assert_eq!(classify("ERROR victory: device removed"), LogLevel::Error);
        assert_eq!(classify("thread 'main' panicked at src/x.rs"), LogLevel::Error);
        assert_eq!(classify("frame 120 took 48 ms"), LogLevel::Info);
        assert_eq!(classify("terrorist"), LogLevel::Info);
    }

    #[test]
    fn ring_buffer_drops_oldest_and_ids_increase() {
        let s = LogStore::new(2, None);
        for i in 0..3 {
            s.launcher(LogLevel::Info, format!("m{i}"));
        }
        let e = s.entries_after(0);
        assert_eq!(e.iter().map(|e| e.text.as_str()).collect::<Vec<_>>(), ["m1", "m2"]);
        assert_eq!(s.entries_after(e[0].id).len(), 1);
        s.clear();
        assert!(s.entries_after(0).is_empty());
    }

    #[test]
    fn launcher_lines_are_written_to_the_file() {
        let t = TempDir::new();
        let f = t.path().join("logs/launcher.log");
        let s = LogStore::new(10, Some(f.clone()));
        s.launcher(LogLevel::Success, "ready");
        s.coolfox_line("INFO from victory");
        let text = std::fs::read_to_string(f).unwrap();
        assert!(text.contains("[Success] ready"));
        assert!(!text.contains("from victory"));
    }
}
