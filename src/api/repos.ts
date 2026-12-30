import { useQuery } from "@tanstack/react-query";
import { call } from "./core";

/** Mirrors `commands::RepoEntry` in Rust. */
export interface RepoEntry {
  path: string;
  name: string;
  kind: "main" | "worktree" | "linked";
  /** The chosen folder it was found under. */
  folder: string;
  /** For a worktree: its main repository's folder. */
  main?: string | null;
  /** For a main repository: how many worktrees it has registered. */
  worktrees?: number;
}

export interface DiscoverResult {
  repos: RepoEntry[];
  /** Places the scan couldn't read. */
  problems: { path: string; detail: string }[];
  /** Chosen folders whose scan stopped early because they held too much. */
  truncated: string[];
  /** How many chosen folders were scanned. */
  folders: number;
  /** Unix seconds. */
  scannedAt: number;
}

export const reposKey = ["repos"] as const;

export function useRepos() {
  return useQuery({
    queryKey: reposKey,
    queryFn: () => call<DiscoverResult>("repos_discover"),
    retry: false,
    // A scan reads up to thousands of folders: never on every window focus.
    refetchOnWindowFocus: false,
    staleTime: 5 * 60_000,
  });
}
