import { useQuery } from "@tanstack/react-query";
import { call } from "./core";

export interface PrSummary {
  open: number;
  drafts: number;
  /** Pull requests with at least one failed check. */
  failing: number;
  /** Pull requests with no failed check but some still running. */
  running: number;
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
    // On open, on F5 / Scan again, and every 5 minutes while the window is
    // in front (React Query pauses the interval when it isn't).
    staleTime: FIVE_MINUTES,
    refetchInterval: FIVE_MINUTES,
  });
}
