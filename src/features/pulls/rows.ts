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

export interface Collected {
  rows: PrRow[];
  /** Repositories whose pull requests couldn't be read (and no older
   * reading to fall back on), with what to do. */
  failed: { repo: string; title: string; action: string; offline: boolean }[];
  /** Repositories with more open pull requests than were listed. */
  truncated: string[];
  /** Repositories on GitHub (read or not). */
  onGithub: number;
  /** Repositories still waiting for their first reading. */
  waiting: number;
}

/** Gathers every repository's pull requests. An offline repository with an
 * earlier reading keeps those rows, marked as old; any other failure is
 * listed, never dropped silently. A GitHub repository checked out more than
 * once (a worktree, a second clone) is listed once, under its main checkout
 * when there is one. */
export function collect(
  repos: RepoEntry[],
  byPath: Map<string, GithubInfo>,
  lastGood: Map<string, LastGood>,
): Collected {
  const out: Collected = { rows: [], failed: [], truncated: [], onGithub: 0, waiting: 0 };
  const seen = new Set<string>();
  // Main checkouts first, so a GitHub repository is named after it.
  const ordered = [
    ...repos.filter((r) => r.kind === "main"),
    ...repos.filter((r) => r.kind !== "main"),
  ];
  for (const r of ordered) {
    const info = byPath.get(r.path);
    if (!info) {
      out.waiting += 1;
      continue;
    }
    if (info.state === "notGithub") continue;
    out.onGithub += 1;
    let source: { info: Extract<GithubInfo, { state: "ok" }>; staleFrom?: number } | undefined;
    if (info.state === "ok") {
      source = { info };
    } else {
      const old = info.offline ? lastGood.get(r.path) : undefined;
      if (old) source = { info: old.info, staleFrom: old.at };
      else
        out.failed.push({
          repo: r.name,
          title: info.title,
          action: info.action,
          offline: info.offline,
        });
    }
    if (!source) continue;
    const slug = `${source.info.repo.owner}/${source.info.repo.name}`.toLowerCase();
    if (seen.has(slug)) continue;
    seen.add(slug);
    if (source.info.prs.more) out.truncated.push(r.name);
    for (const pr of source.info.pulls ?? []) {
      out.rows.push({ pr, repo: r.name, repoPath: r.path, staleFrom: source.staleFrom });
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
