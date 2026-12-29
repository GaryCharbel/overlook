import { useQuery } from "@tanstack/react-query";
import { call } from "./core";

export type Head =
  | { kind: "branch"; name: string; oid: string }
  | { kind: "detached"; oid: string }
  | { kind: "unborn"; name: string };

export interface Upstream {
  name: string;
  ahead: number | null;
  behind: number | null;
  gone: boolean;
}

export interface StatusSummary {
  head: Head;
  upstream: Upstream | null;
  /** Tracked files with any change, each counted once. */
  changedEntries: number;
  staged: number;
  unstaged: number;
  untrackedItems: number;
  conflicted: number;
  stashes: number;
  /** False when git printed something Overlook didn't understand. */
  reliable: boolean;
}

export type StatusReading =
  { state: "ok"; status: StatusSummary } | { state: "failed"; title: string; action: string };

export interface StatusResult {
  repos: { path: string; reading: StatusReading }[];
  /** Unix seconds. */
  checkedAt: number;
}

export const statusKey = (paths: string[]) => ["status", ...paths] as const;

export function useRepoStatus(paths: string[]) {
  return useQuery({
    queryKey: statusKey(paths),
    queryFn: () => call<StatusResult>("repos_status", { paths }),
    enabled: paths.length > 0,
    retry: false,
    // Cheap enough to refresh when you come back to the window, but not
    // more than every 30 s.
    staleTime: 30_000,
  });
}
