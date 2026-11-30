//! Direct process execution (no shell, no PowerShell) behind a trait, so the engine can be
//! tested with a scripted mock instead of the real game.

use std::collections::BTreeMap;
use std::io::{self, BufRead, BufReader, Read};
use std::path::PathBuf;
use std::process::{Child, Command, Stdio};
use std::sync::mpsc::{self, Receiver};
use std::thread;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CommandSpec {
    pub program: PathBuf,
    pub args: Vec<String>,
    pub cwd: PathBuf,
    /// The COMPLETE environment of the child (the parent's is not inherited implicitly).
    pub env: BTreeMap<String, String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ExitInfo {
    pub code: Option<i32>,
}

impl ExitInfo {
    pub fn success(&self) -> bool {
        self.code == Some(0)
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OutputLine {
    pub stderr: bool,
    pub text: String,
}

pub trait ProcessHandle: Send {
    fn id(&self) -> Option<u32>;
    fn try_wait(&mut self) -> io::Result<Option<ExitInfo>>;
    /// Output received since the last call.
    fn drain_output(&mut self) -> Vec<OutputLine>;
    /// Asks the process to close (does not force it).
    fn request_stop(&mut self) -> io::Result<()>;
    /// Forces the process to end.
    fn kill(&mut self) -> io::Result<()>;
}

pub trait ProcessRunner: Send + Sync {
    fn spawn(&self, spec: &CommandSpec) -> io::Result<Box<dyn ProcessHandle>>;
}

// ---------------------------------------------------------------------------------------------
// Real implementation
// ---------------------------------------------------------------------------------------------

pub struct StdRunner;

struct StdHandle {
    child: Child,
    rx: Receiver<OutputLine>,
}

fn pump<R: Read + Send + 'static>(reader: R, stderr: bool, tx: mpsc::Sender<OutputLine>) {
    thread::spawn(move || {
        let mut r = BufReader::new(reader);
        let mut buf = Vec::new();
        loop {
            buf.clear();
            match r.read_until(b'\n', &mut buf) {
                Ok(0) | Err(_) => break,
                Ok(_) => {
                    let text = String::from_utf8_lossy(&buf).trim_end_matches(['\r', '\n']).to_string();
                    if tx.send(OutputLine { stderr, text }).is_err() {
                        break;
                    }
                }
            }
        }
    });
}

impl ProcessRunner for StdRunner {
    fn spawn(&self, spec: &CommandSpec) -> io::Result<Box<dyn ProcessHandle>> {
        let mut cmd = Command::new(&spec.program);
        cmd.args(&spec.args)
            .current_dir(&spec.cwd)
            .env_clear()
            .envs(&spec.env)
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped());
        #[cfg(windows)]
        {
            use std::os::windows::process::CommandExt;
            cmd.creation_flags(0x0800_0000); // CREATE_NO_WINDOW: no extra console window
        }
        let mut child = cmd.spawn()?;
        let (tx, rx) = mpsc::channel();
        if let Some(o) = child.stdout.take() {
            pump(o, false, tx.clone());
        }
        if let Some(e) = child.stderr.take() {
            pump(e, true, tx);
        }
        Ok(Box::new(StdHandle { child, rx }))
    }
}

impl ProcessHandle for StdHandle {
    fn id(&self) -> Option<u32> {
        Some(self.child.id())
    }
    fn try_wait(&mut self) -> io::Result<Option<ExitInfo>> {
        Ok(self.child.try_wait()?.map(|s| ExitInfo { code: s.code() }))
    }
    fn drain_output(&mut self) -> Vec<OutputLine> {
        self.rx.try_iter().collect()
    }
    fn request_stop(&mut self) -> io::Result<()> {
        let pid = self.child.id().to_string();
        // `taskkill` without /F asks the process tree to close its windows (WM_CLOSE).
        #[cfg(windows)]
        let status = Command::new("taskkill").args(["/PID", &pid, "/T"]).stdout(Stdio::null()).stderr(Stdio::null()).status();
        #[cfg(not(windows))]
        let status = Command::new("kill").args(["-TERM", &pid]).status();
        status.map(|_| ())
    }
    fn kill(&mut self) -> io::Result<()> {
        self.child.kill()
    }
}

// ---------------------------------------------------------------------------------------------
// Scripted mock (used by tests, public so the UI crate can test against it too)
// ---------------------------------------------------------------------------------------------

pub mod mock {
    use super::*;
    use std::sync::{Arc, Mutex};

    #[derive(Debug, Clone)]
    pub struct Script {
        pub output: Vec<OutputLine>,
        /// How many `try_wait` calls return "still running" before the process exits by itself.
        /// `u32::MAX` = never exits on its own.
        pub polls_before_exit: u32,
        pub exit_code: i32,
        pub spawn_error: Option<io::ErrorKind>,
        /// `request_stop` has no effect: only `kill` ends the process.
        pub ignore_stop_request: bool,
    }

    impl Default for Script {
        fn default() -> Self {
            Script { output: vec![], polls_before_exit: 0, exit_code: 0, spawn_error: None, ignore_stop_request: false }
        }
    }

    impl Script {
        pub fn lines(mut self, l: &[&str]) -> Self {
            self.output = l.iter().map(|t| OutputLine { stderr: false, text: (*t).into() }).collect();
            self
        }
        pub fn exits_with(mut self, code: i32) -> Self {
            self.exit_code = code;
            self
        }
        pub fn runs_until_stopped(mut self) -> Self {
            self.polls_before_exit = u32::MAX;
            self
        }
    }

    /// Hands out one `Script` per `spawn` call, in order, and records every `CommandSpec`.
    pub struct MockRunner {
        scripts: Mutex<std::collections::VecDeque<Script>>,
        pub spawned: Arc<Mutex<Vec<CommandSpec>>>,
        pub events: Arc<Mutex<Vec<String>>>,
    }

    impl MockRunner {
        pub fn new(scripts: Vec<Script>) -> Self {
            Self { scripts: Mutex::new(scripts.into()), spawned: Default::default(), events: Default::default() }
        }
    }

    struct MockHandle {
        script: Script,
        polls: u32,
        stopped: bool,
        killed: bool,
        delivered: bool,
        events: Arc<Mutex<Vec<String>>>,
    }

    impl ProcessRunner for MockRunner {
        fn spawn(&self, spec: &CommandSpec) -> io::Result<Box<dyn ProcessHandle>> {
            self.spawned.lock().unwrap().push(spec.clone());
            let script = self.scripts.lock().unwrap().pop_front().unwrap_or_default();
            if let Some(kind) = script.spawn_error {
                return Err(io::Error::new(kind, "mock spawn failure"));
            }
            Ok(Box::new(MockHandle { script, polls: 0, stopped: false, killed: false, delivered: false, events: self.events.clone() }))
        }
    }

    impl ProcessHandle for MockHandle {
        fn id(&self) -> Option<u32> {
            Some(4242)
        }
        fn try_wait(&mut self) -> io::Result<Option<ExitInfo>> {
            if self.killed {
                return Ok(Some(ExitInfo { code: None }));
            }
            if self.stopped && !self.script.ignore_stop_request {
                return Ok(Some(ExitInfo { code: Some(0) }));
            }
            if self.polls >= self.script.polls_before_exit {
                return Ok(Some(ExitInfo { code: Some(self.script.exit_code) }));
            }
            self.polls += 1;
            Ok(None)
        }
        fn drain_output(&mut self) -> Vec<OutputLine> {
            if self.delivered {
                return vec![];
            }
            self.delivered = true;
            std::mem::take(&mut self.script.output)
        }
        fn request_stop(&mut self) -> io::Result<()> {
            self.events.lock().unwrap().push("request_stop".into());
            self.stopped = true;
            Ok(())
        }
        fn kill(&mut self) -> io::Result<()> {
            self.events.lock().unwrap().push("kill".into());
            self.killed = true;
            Ok(())
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[cfg(not(windows))]
    #[test]
    fn std_runner_runs_a_real_process_directly_with_args_env_and_cwd() {
        let mut env = BTreeMap::new();
        env.insert("COOLFOX_TEST_VAR".to_string(), "hello world".to_string());
        let spec = CommandSpec {
            program: PathBuf::from("/bin/sh"),
            args: vec!["-c".into(), "echo \"$COOLFOX_TEST_VAR\"; echo oops 1>&2; pwd; exit 3".into()],
            cwd: std::env::temp_dir(),
            env,
        };
        let mut h = StdRunner.spawn(&spec).unwrap();
        let exit = loop {
            if let Some(e) = h.try_wait().unwrap() {
                break e;
            }
            std::thread::sleep(std::time::Duration::from_millis(5));
        };
        std::thread::sleep(std::time::Duration::from_millis(50));
        let out = h.drain_output();
        assert_eq!(exit.code, Some(3));
        assert!(out.iter().any(|l| l.text == "hello world" && !l.stderr));
        assert!(out.iter().any(|l| l.text == "oops" && l.stderr));
    }

    #[cfg(not(windows))]
    #[test]
    fn std_runner_does_not_leak_the_parent_environment() {
        std::env::set_var("COOLFOX_LEAK_CHECK", "leaked");
        let spec = CommandSpec {
            program: PathBuf::from("/bin/sh"),
            args: vec!["-c".into(), "echo \"[${COOLFOX_LEAK_CHECK}]\"".into()],
            cwd: std::env::temp_dir(),
            env: BTreeMap::new(),
        };
        let mut h = StdRunner.spawn(&spec).unwrap();
        while h.try_wait().unwrap().is_none() {
            std::thread::sleep(std::time::Duration::from_millis(5));
        }
        std::thread::sleep(std::time::Duration::from_millis(50));
        assert!(h.drain_output().iter().any(|l| l.text == "[]"));
    }

    #[cfg(not(windows))]
    #[test]
    fn stop_then_kill_end_a_real_process() {
        let spec = CommandSpec { program: PathBuf::from("/bin/sleep"), args: vec!["30".into()], cwd: std::env::temp_dir(), env: BTreeMap::new() };
        let mut h = StdRunner.spawn(&spec).unwrap();
        assert!(h.try_wait().unwrap().is_none());
        h.request_stop().unwrap();
        for _ in 0..200 {
            if h.try_wait().unwrap().is_some() {
                return;
            }
            std::thread::sleep(std::time::Duration::from_millis(10));
        }
        h.kill().unwrap();
        assert!(h.try_wait().unwrap().is_some() || { std::thread::sleep(std::time::Duration::from_millis(100)); h.try_wait().unwrap().is_some() });
    }
}
