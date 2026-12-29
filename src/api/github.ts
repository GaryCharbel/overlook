import { useQuery, useQueryClient, type QueryClient } from "@tanstack/react-query";
import { call } from "./core";

export interface PrSummary {
  /** Counted open pull requests (at most 100). */
  open: number;
  /** More open pull requests exist than were counted. */
  more: boolean;
  drafts: number;
  /** Pull requests with at least one failed check. */
  failing: number;
  /** Pull requests with no failed check but some still running. */
  running: number;
  /** Pull requests with a check state Overlook doesn't recognise. */
  unknown: number;
}

/** Mirrors `core::pulls` in Rust. */
export type Blocker =
  | { kind: "draft" }
  | { kind: "conflicts" }
  | { kind: "checksFailing" }
  | { kind: "changesRequested" }
  | { kind: "reviewRequired" }
  | { kind: "behindBase" }
  | { kind: "checksRunning" }
  | { kind: "blockedByRules" };

export type Unclear =
  | { kind: "stillChecking" }
  | { kind: "checksUnknown" }
  | { kind: "checksNotListed" }
  | {
      kind: "unrecognised";
      field: "mergeable" | "mergeState" | "reviewDecision";
      value: string;
    };

export interface PullRequest {
  number: number;
  title: string;
  /** Always a github.com pull request page (built in Rust). */
  url: string;
  head: string;
  base: string;
  /** Empty if GitHub didn't say. */
  author: string;
  authorIsBot: boolean;
  draft: boolean;
  /** ISO 8601. */
  updatedAt: string;
  checks: {
    passed: number;
    failed: number;
    running: number;
    unknown: number;
    failedNames: string[];
  };
  /** Most pressing first. */
  blockers: Blocker[];
  unclear: Unclear[];
  state: "draft" | "blocked" | "unclear" | "ready";
}

export type GithubInfo =
  | { state: "notGithub" }
  | {
      state: "ok";
      repo: { owner: string; name: string };
      prs: PrSummary;
      pulls: PullRequest[];
    }
  | { state: "failed"; title: string; action: string; offline: boolean };

export interface GithubResult {
  repos: { path: string; github: GithubInfo }[];
  /** Unix seconds. */
  fetchedAt: number;
}

export type GithubOk = Extract<GithubInfo, { state: "ok" }>;

/** The last successful reading of one repository and when it was taken. */
export interface LastGood {
  info: GithubOk;
  /** Unix seconds. */
  at: number;
}

const FIVE_MINUTES = 5 * 60_000;
const lastGoodKey = ["github-last-good"] as const;

/** Keeps each repository's last successful reading, so a refresh that can't
 * reach GitHub shows that data as old instead of losing it. Stored with the
 * query client, so every screen sees it and it survives switching screens.
 * Only repositories in the latest list are kept. */
function rememberGood(client: QueryClient, result: GithubResult) {
  const prev = client.getQueryData<Map<string, LastGood>>(lastGoodKey) ?? new Map();
  const listed = new Set(result.repos.map((r) => r.path));
  const next = new Map([...prev].filter(([path]) => listed.has(path)));
  for (const r of result.repos) {
    if (r.github.state === "ok") next.set(r.path, { info: r.github, at: result.fetchedAt });
  }
  client.setQueryData(lastGoodKey, next);
}

/** Each repository's last successful GitHub reading (see `rememberGood`). */
export function useGithubLastGood(): Map<string, LastGood> {
  const { data } = useQuery({
    queryKey: lastGoodKey,
    // Only ever written by useRepoGithub; never fetched.
    queryFn: () => new Map<string, LastGood>(),
    enabled: false,
    initialData: () => new Map<string, LastGood>(),
    staleTime: Infinity,
    gcTime: Infinity,
  });
  return data;
}

export function useRepoGithub(paths: string[]) {
  const client = useQueryClient();
  return useQuery({
    queryKey: ["github", ...paths],
    queryFn: async () => {
      const result = await call<GithubResult>("repos_github", { paths });
      rememberGood(client, result);
      return result;
    },
    enabled: paths.length > 0,
    retry: false,
    // On open, on F5 / Scan again, and every 5 minutes while the window has
    // focus (decision 6): React Query follows window focus (see
    // app/focus.ts), pauses the interval without it, and refreshes stale
    // data when you come back to the window.
    staleTime: FIVE_MINUTES,
    refetchInterval: FIVE_MINUTES,
  });
}
