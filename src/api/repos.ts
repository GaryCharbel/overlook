import { useQuery } from "@tanstack/react-query";
import { call } from "./core";

/** Mirrors `commands::RepoEntry` in Rust. */
export interface RepoEntry {
  path: string;
  name: string;
  kind: "main" | "worktree" | "linked";
  /** The chosen folder it was found under. */
  folder: string;
}

export interface DiscoverResult {
  repos: RepoEntry[];
  /** Places the scan couldn't read. */
  problems: { path: string; detail: string }[];
  truncated: boolean;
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
    staleTime: 60_000,
  });
}
