import type { GithubInfo, LastGood, PullRequest } from "../../api/github";
import type { RepoEntry } from "../../api/repos";

/** One pull request row, with where it came from. */
export interface PrRow {
  pr: PullRequest;
  repo: string;
  repoPath: string;
  /** Set when GitHub couldn't be reached and this is an older reading:
   * Unix seconds of that reading. */
  staleFrom?: number;
}

export interface Failure {
  /** Repositories (names) that failed this same way. */
  repos: { name: string; path: string }[];
  title: string;
  action: string;
}

export interface Collected {
  rows: PrRow[];
  /** Repositories whose pull requests couldn't be read (and no older
   * reading to fall back on), grouped by what happened. */
  failed: Failure[];
  /** Repositories with more open pull requests than were listed. */
  truncated: string[];
  /** Repositories on GitHub (read or not). */
  onGithub: number;
}

type Source = {
  info: Extract<GithubInfo, { state: "ok" }>;
  repo: RepoEntry;
  staleFrom?: number;
};

/** Gathers every repository's pull requests. An offline repository with an
 * earlier reading keeps those rows, marked as old; any other failure is
 * listed, never dropped silently, with repositories that failed the same way
 * together. A GitHub repository checked out more than once (a worktree, a
 * second clone) is listed once: a fresh reading wins over an old one, then
 * the main checkout. */
export function collect(
  repos: RepoEntry[],
  byPath: Map<string, GithubInfo>,
  lastGood: Map<string, LastGood>,
): Collected {
  const out: Collected = { rows: [], failed: [], truncated: [], onGithub: 0 };
  const best = new Map<string, Source>();
  const better = (a: Source, b: Source) => {
    if ((a.staleFrom === undefined) !== (b.staleFrom === undefined))
      return a.staleFrom === undefined;
    return a.repo.kind === "main" && b.repo.kind !== "main";
  };
  for (const r of repos) {
    const info = byPath.get(r.path);
    if (!info || info.state === "notGithub") continue;
    out.onGithub += 1;
    let source: Source | undefined;
    if (info.state === "ok") {
      source = { info, repo: r };
    } else {
      const old = info.offline ? lastGood.get(r.path) : undefined;
      if (old) {
        source = { info: old.info, repo: r, staleFrom: old.at };
      } else {
        const same = out.failed.find((f) => f.title === info.title && f.action === info.action);
        if (same) same.repos.push({ name: r.name, path: r.path });
        else
          out.failed.push({
            repos: [{ name: r.name, path: r.path }],
            title: info.title,
            action: info.action,
          });
      }
    }
    if (!source) continue;
    const slug = `${source.info.repo.owner}/${source.info.repo.name}`.toLowerCase();
    const current = best.get(slug);
    if (!current || better(source, current)) best.set(slug, source);
  }
  for (const s of best.values()) {
    if (s.info.prs.more) out.truncated.push(s.repo.name);
    for (const pr of s.info.pulls ?? []) {
      out.rows.push({ pr, repo: s.repo.name, repoPath: s.repo.path, staleFrom: s.staleFrom });
    }
  }
  return out;
}

export type GroupKey = "blocked" | "unclear" | "ready" | "draft";

/** Blocked first (what needs you), then what Overlook couldn't tell, then
 * ready to merge, then drafts. Unclear is never folded into Ready. */
export const GROUP_ORDER: GroupKey[] = ["blocked", "unclear", "ready", "draft"];

/** Rows by state, newest update first within each group. */
export function group(rows: PrRow[]): Record<GroupKey, PrRow[]> {
  const groups: Record<GroupKey, PrRow[]> = { blocked: [], unclear: [], ready: [], draft: [] };
  for (const row of rows) groups[row.pr.state].push(row);
  for (const key of GROUP_ORDER) {
    // ISO 8601 times sort as text.
    groups[key].sort((a, b) => b.pr.updatedAt.localeCompare(a.pr.updatedAt));
  }
  return groups;
}
