//! Starts `git` and `gh`. The only place in Overlook that runs a process.
//!
//! Every command is checked by [`crate::core::policy`] before it starts.
//! Reads never take optional locks (`GIT_OPTIONAL_LOCKS=0`), never prompt,
//! never start fsmonitor, never look above the given folder for a
//! repository, never open a console window, and are killed after a timeout.
//! Credentials embedded in URLs are removed from everything they print.

use std::io::Read;
use std::path::Path;
use std::process::{Child, Command, Stdio};
use std::sync::mpsc;
use std::thread;
use std::time::{Duration, Instant};

use crate::core::policy::{self, Refusal, Tool};
use crate::core::redact::redact_url_credentials;

/// Environment variables that could point git at another repository or
/// config, run a program, or prompt. Removed from every child.
const SCRUBBED_ENV: &[&str] = &[
    "GIT_DIR",
    "GIT_WORK_TREE",
    "GIT_INDEX_FILE",
    "GIT_OBJECT_DIRECTORY",
    "GIT_ALTERNATE_OBJECT_DIRECTORIES",
    "GIT_COMMON_DIR",
    "GIT_NAMESPACE",
    "GIT_CONFIG",
    "GIT_CONFIG_GLOBAL",
    "GIT_CONFIG_SYSTEM",
    "GIT_CONFIG_COUNT",
    "GIT_CONFIG_PARAMETERS",
    "GIT_EXTERNAL_DIFF",
    "GIT_SSH",
    "GIT_SSH_COMMAND",
    "GIT_ASKPASS",
    "SSH_ASKPASS",
    "GIT_EDITOR",
    "GIT_SEQUENCE_EDITOR",
    "GIT_TRACE",
    "GIT_TRACE2",
    "GIT_TRACE2_EVENT",
    "GIT_TRACE2_PERF",
    "GIT_EXEC_PATH",
    "GH_HOST",
    "GH_REPO",
    "GH_DEBUG",
    "GH_ENTERPRISE_TOKEN",
    "GITHUB_ENTERPRISE_TOKEN",
];

/// How long to wait for the output pipes after the process exits. A
/// grandchild that keeps a pipe open must not hang the reader.
const DRAIN_GRACE: Duration = Duration::from_secs(2);

/// What a finished process printed. A non-zero exit is not an error here:
/// readers decide what an exit code means for them.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Output {
    pub code: Option<i32>,
    pub stdout: String,
    pub stderr: String,
}

impl Output {
    pub fn success(&self) -> bool {
        self.code == Some(0)
    }
}

#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum RunError {
    #[error("refused by the read-only policy: {0}")]
    Refused(#[from] Refusal),
    #[error("{0} is not installed or not on PATH")]
    NotInstalled(Tool),
    #[error("{tool} did not answer within {} s", after.as_secs())]
    TimedOut { tool: Tool, after: Duration },
    #[error("{tool} could not be started: {message}")]
    Io { tool: Tool, message: String },
    #[error("git needs a repository folder to run in")]
    NoFolder,
}

/// Runs commands. Readers take `&dyn Runner` so tests can fake gh.
pub trait Runner: Send + Sync {
    fn run(&self, tool: Tool, cwd: Option<&Path>, args: &[&str]) -> Result<Output, RunError>;
}

pub struct SystemRunner {
    timeout: Duration,
    git_program: String,
    gh_program: String,
}

impl Default for SystemRunner {
    fn default() -> Self {
        Self {
            timeout: Duration::from_secs(20),
            git_program: "git".into(),
            gh_program: "gh".into(),
        }
    }
}

impl SystemRunner {
    pub fn with_timeout(mut self, timeout: Duration) -> Self {
        self.timeout = timeout;
        self
    }

    /// Overrides the program started for a tool (tests: a missing program).
    pub fn with_program(mut self, tool: Tool, program: impl Into<String>) -> Self {
        match tool {
            Tool::Git => self.git_program = program.into(),
            Tool::Gh => self.gh_program = program.into(),
        }
        self
    }

    fn command(&self, tool: Tool, cwd: Option<&Path>, args: &[&str]) -> Command {
        let mut cmd = match tool {
            Tool::Git => {
                let mut c = Command::new(&self.git_program);
                // Fixed prefix, not checked by the policy because it is always
                // the same: plain unquoted output, and no repository setting
                // that starts a program or writes (fsmonitor daemon,
                // untracked cache, ext:: transport).
                c.args([
                    "-c",
                    "color.ui=never",
                    "-c",
                    "core.quotePath=false",
                    "-c",
                    "core.fsmonitor=false",
                    "-c",
                    "core.untrackedCache=false",
                    "-c",
                    "protocol.ext.allow=never",
                    "-c",
                    "gpg.program=false",
                ]);
                c.env("GIT_OPTIONAL_LOCKS", "0")
                    .env("GIT_TERMINAL_PROMPT", "0")
                    .env("GCM_INTERACTIVE", "never")
                    .env("GIT_PAGER", "cat")
                    .env("LC_ALL", "C")
                    .env("LANG", "C");
                // Never discover a repository above the folder we were given.
                if let Some(parent) = cwd.and_then(Path::parent) {
                    c.env("GIT_CEILING_DIRECTORIES", parent);
                }
                c
            }
            Tool::Gh => {
                let mut c = Command::new(&self.gh_program);
                c.env("GH_PROMPT_DISABLED", "1")
                    .env("GH_NO_UPDATE_NOTIFIER", "1")
                    .env("GH_PAGER", "cat")
                    .env("NO_COLOR", "1")
                    .env("CLICOLOR", "0");
                c
            }
        };
        for var in SCRUBBED_ENV {
            cmd.env_remove(var);
        }
        cmd.args(args)
            .env("PAGER", "cat")
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped());
        if let Some(dir) = cwd {
            cmd.current_dir(dir);
        }
        #[cfg(windows)]
        {
            use std::os::windows::process::CommandExt;
            const CREATE_NO_WINDOW: u32 = 0x0800_0000;
            cmd.creation_flags(CREATE_NO_WINDOW);
        }
        cmd
    }
}

impl Runner for SystemRunner {
    fn run(&self, tool: Tool, cwd: Option<&Path>, args: &[&str]) -> Result<Output, RunError> {
        policy::check(tool, args)?;
        if tool == Tool::Git && cwd.is_none() && args != ["--version"] {
            return Err(RunError::NoFolder);
        }
        let child = self.command(tool, cwd, args).spawn().map_err(|e| {
            if e.kind() == std::io::ErrorKind::NotFound {
                RunError::NotInstalled(tool)
            } else {
                RunError::Io {
                    tool,
                    message: e.to_string(),
                }
            }
        })?;
        wait_with_timeout(tool, child, self.timeout)
    }
}

fn drain(mut pipe: impl Read + Send + 'static) -> mpsc::Receiver<String> {
    let (tx, rx) = mpsc::channel();
    thread::spawn(move || {
        let mut buf = Vec::new();
        let _ = pipe.read_to_end(&mut buf);
        let _ = tx.send(redact_url_credentials(&String::from_utf8_lossy(&buf)));
    });
    rx
}

fn wait_with_timeout(tool: Tool, mut child: Child, timeout: Duration) -> Result<Output, RunError> {
    // Read both pipes while waiting so a chatty process can't fill a pipe
    // buffer and block forever.
    let stdout = child.stdout.take().map(drain);
    let stderr = child.stderr.take().map(drain);
    let started = Instant::now();
    let status = loop {
        match child.try_wait() {
            Ok(Some(status)) => break status,
            Ok(None) if started.elapsed() >= timeout => {
                let _ = child.kill();
                let _ = child.wait();
                return Err(RunError::TimedOut {
                    tool,
                    after: timeout,
                });
            }
            Ok(None) => thread::sleep(Duration::from_millis(10)),
            Err(e) => {
                return Err(RunError::Io {
                    tool,
                    message: e.to_string(),
                });
            }
        }
    };
    // Bounded: if a grandchild still holds a pipe, take what's there later
    // rather than hang (the reader thread ends when the grandchild does).
    let deadline = Instant::now() + DRAIN_GRACE;
    let join = |rx: Option<mpsc::Receiver<String>>| {
        rx.and_then(|rx| {
            rx.recv_timeout(deadline.saturating_duration_since(Instant::now()))
                .ok()
        })
        .unwrap_or_default()
    };
    Ok(Output {
        code: status.code(),
        stdout: join(stdout),
        stderr: join(stderr),
    })
}
