import type { RepoEntry } from "../../api/repos";
import type { StatusReading } from "../../api/status";

/** Folder paths compare in any slash style or letter case (Windows). */
export function folderKey(path: string): string {
  return path.trim().replace(/\\/g, "/").replace(/\/+$/, "").toLowerCase();
}

export interface Folded {
  /** Repositories to list: everything except worktrees whose repository is
   * listed too (decision 13: worktrees belong to their repository). */
  shown: RepoEntry[];
  /** For each listed repository (by path), the worktrees folded into it. */
  worktreesOf: Map<string, RepoEntry[]>;
}

export function foldWorktrees(repos: RepoEntry[]): Folded {
  const byKey = new Map(repos.map((r) => [folderKey(r.path), r]));
  const worktreesOf = new Map<string, RepoEntry[]>();
  const shown: RepoEntry[] = [];
  for (const r of repos) {
    const main = r.kind === "worktree" && r.main ? byKey.get(folderKey(r.main)) : undefined;
    if (main && main !== r) {
      worktreesOf.set(main.path, [...(worktreesOf.get(main.path) ?? []), r]);
    } else {
      shown.push(r);
    }
  }
  return { shown, worktreesOf };
}

/** A worktree whose state needs a look keeps its own line under its
 * repository: a failed read, changes, conflicts, partly unread, commits not
 * pushed or not pulled, or an upstream deleted. Problems are never folded
 * away. Not read yet: folded (the tag says it's being checked). */
export function needsAttention(reading: StatusReading | undefined): boolean {
  if (!reading) return false;
  if (reading.state === "failed") return true;
  const s = reading.status;
  if (s.changedEntries + s.untrackedItems + s.conflicted > 0 || !s.reliable) return true;
  const up = s.upstream;
  return (
    !!up && (up.gone || up.ahead === null || up.behind === null || up.ahead > 0 || up.behind > 0)
  );
}

/** "+3 worktrees" for a repository: every worktree Git has registered,
 * found in your folders or not. `shownBelow` are the folded ones that keep
 * their own line because they need a look; `checking` haven't been read yet
 * and `unreadable` couldn't be read (the status read failed); neither is
 * ever called fine.
 * Null when it has none. */
export function worktreesLabel(
  repo: RepoEntry,
  folded: RepoEntry[],
  shownBelow: string[],
  checking: string[],
  unreadable: string[] = [],
): { text: string; tip: string } | null {
  const total = Math.max(repo.worktrees ?? 0, folded.length);
  if (total === 0) return null;
  const elsewhere = total - folded.length;
  const quiet = folded
    .map((w) => w.name)
    .filter((n) => !shownBelow.includes(n) && !checking.includes(n) && !unreadable.includes(n));
  const parts = [
    quiet.length > 0 && `Nothing to look at in: ${quiet.join(", ")}.`,
    shownBelow.length > 0 && `Shown below because they need a look: ${shownBelow.join(", ")}.`,
    unreadable.length > 0 && `Couldn't be read: ${unreadable.join(", ")}.`,
    checking.length > 0 && `Not read yet: ${checking.join(", ")}.`,
    elsewhere > 0 &&
      `${elsewhere} more ${elsewhere === 1 ? "isn't" : "aren't"} listed here (outside your folders, not matched, or deleted).`,
  ].filter(Boolean);
  return {
    text: `+${total} worktree${total === 1 ? "" : "s"}`,
    tip: parts.join(" "),
  };
}

/** The repositories whose GitHub data is read: the listed ones, not the
 * worktrees folded into them (same GitHub repository, so a second read only
 * costs a gh call and counts a failure twice). Repositories and Pull
 * requests both use this, so they share one cached reading. */
export function githubPaths(repos: RepoEntry[]): string[] {
  return foldWorktrees(repos).shown.map((r) => r.path);
}
