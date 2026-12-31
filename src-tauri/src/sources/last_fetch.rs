//! When a repository last fetched (FETCH_HEAD's time), so the screens can
//! say how old its GitHub copies (`origin/…`) are. Read-only: one
//! `rev-parse` and a file-time look, no optional locks.

use std::path::Path;
use std::time::UNIX_EPOCH;

use serde::Serialize;

use crate::core::policy::Tool;
use crate::sources::runner::Runner;

/// When the repository last fetched. Sent to the screen as is.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum Fetched {
    /// Never: the GitHub side is as of the clone.
    Never,
    /// Unix seconds.
    At { at: u64 },
    /// Couldn't be told.
    Unknown,
}

/// When the repository last fetched: FETCH_HEAD's time, in the shared git
/// folder (worktrees share it). No FETCH_HEAD means never fetched.
pub fn last_fetched(runner: &dyn Runner, repo: &Path) -> Fetched {
    let Some(out) = runner
        .run(Tool::Git, Some(repo), &["rev-parse", "--git-common-dir"])
        .ok()
        .filter(|o| o.success())
    else {
        return Fetched::Unknown;
    };
    let dir = out.stdout.trim();
    let dir = if Path::new(dir).is_absolute() {
        Path::new(dir).to_path_buf()
    } else {
        repo.join(dir)
    };
    match std::fs::metadata(dir.join("FETCH_HEAD")) {
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Fetched::Never,
        Err(_) => Fetched::Unknown,
        Ok(meta) => meta
            .modified()
            .ok()
            .and_then(|m| m.duration_since(UNIX_EPOCH).ok())
            .map_or(Fetched::Unknown, |d| Fetched::At { at: d.as_secs() }),
    }
}
