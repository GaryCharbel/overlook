//! Starts `git` and `gh`. The only place in Overlook that runs a process.
//!
//! Every command is checked by [`crate::core::policy`] before it starts.
//! Reads never take optional locks (`GIT_OPTIONAL_LOCKS=0`), never prompt,
//! never open a console window, and are killed after a timeout.

use std::io::Read;
use std::path::Path;
use std::process::{Child, Command, Stdio};
use std::thread;
use std::time::{Duration, Instant};

use crate::core::policy::{self, Refusal, Tool};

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
                // Fixed prefix: plain, unquoted output. Not checked by the
                // policy because it is always the same and only reads config.
                c.args(["-c", "color.ui=never", "-c", "core.quotePath=false"]);
                c.env("GIT_OPTIONAL_LOCKS", "0")
                    .env("GIT_TERMINAL_PROMPT", "0")
                    .env("GIT_PAGER", "cat")
                    .env("LC_ALL", "C")
                    .env("LANG", "C");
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

fn drain(mut pipe: impl Read + Send + 'static) -> thread::JoinHandle<String> {
    thread::spawn(move || {
        let mut buf = Vec::new();
        let _ = pipe.read_to_end(&mut buf);
        String::from_utf8_lossy(&buf).into_owned()
    })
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
    let join = |h: Option<thread::JoinHandle<String>>| {
        h.map(|h| h.join().unwrap_or_default()).unwrap_or_default()
    };
    Ok(Output {
        code: status.code(),
        stdout: join(stdout),
        stderr: join(stderr),
    })
}
