import { useQuery } from "@tanstack/react-query";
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

export type GithubInfo =
  | { state: "notGithub" }
  | { state: "ok"; repo: { owner: string; name: string }; prs: PrSummary }
  | { state: "failed"; title: string; action: string; offline: boolean };

export interface GithubResult {
  repos: { path: string; github: GithubInfo }[];
  /** Unix seconds. */
  fetchedAt: number;
}

const FIVE_MINUTES = 5 * 60_000;

export function useRepoGithub(paths: string[]) {
  return useQuery({
    queryKey: ["github", ...paths],
    queryFn: () => call<GithubResult>("repos_github", { paths }),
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
