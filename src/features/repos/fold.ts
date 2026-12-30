import type { RepoEntry } from "../../api/repos";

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

/** "+3 worktrees" for a repository: every worktree Git has registered,
 * found in your folders or not. Null when it has none. */
export function worktreesLabel(
  repo: RepoEntry,
  folded: RepoEntry[],
  withChanges: string[],
): { text: string; tip: string; attention: boolean } | null {
  const total = Math.max(repo.worktrees ?? 0, folded.length);
  if (total === 0) return null;
  const elsewhere = total - folded.length;
  const parts = [
    folded.length > 0 && `In your folders: ${folded.map((w) => w.name).join(", ")}.`,
    elsewhere > 0 &&
      `${elsewhere} more ${elsewhere === 1 ? "is" : "are"} outside your folders (or ${elsewhere === 1 ? "its" : "their"} folder was deleted).`,
    withChanges.length > 0 && `Uncommitted changes in: ${withChanges.join(", ")}.`,
  ].filter(Boolean);
  return {
    text: `+${total} worktree${total === 1 ? "" : "s"}${withChanges.length > 0 ? ` · ${withChanges.length} with changes` : ""}`,
    tip: parts.join(" "),
    attention: withChanges.length > 0,
  };
}
