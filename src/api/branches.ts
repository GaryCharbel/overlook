import { useQuery } from "@tanstack/react-query";
import { call } from "./core";

/** Mirrors `core::branches` in Rust. */
export type Place = "local" | "github" | "both";

export type VsGithub =
  | { kind: "tracking"; ahead: number; behind: number }
  | { kind: "gone" }
  | { kind: "notTracking" }
  | { kind: "unknown" };

export type Merged =
  | { kind: "base" }
  | { kind: "byAncestry" }
  | { kind: "byPullRequest"; number: number }
  | { kind: "noCommitsOfItsOwn" }
  | { kind: "pullRequestDiffers"; number: number }
  | { kind: "no" }
  | { kind: "unknown" };

export interface Branch {
  name: string;
  place: Place;
  /** Local branches only. */
  vsGithub: VsGithub | null;
  /** Checked out in the folder being read. */
  current: boolean;
  /** Checked out in another worktree: its folder. */
  worktree: string | null;
  /** That worktree's folder no longer exists. */
  worktreeMissing: boolean;
  merged: Merged;
  /** null when working = main, for the bases, or unknown. */
  reachedMain: boolean | null;
  /** Against the working branch. */
  vsWorking: { ahead: number; behind: number } | null;
  lastCommit: { at: number | null; author: string; subject: string };
}

export interface Bases {
  workingName: string;
  workingRef: string;
  mainName: string;
  mainRef: string;
}

/** Mirrors `sources::branches::MergedPrs`. */
export type MergedPrsInfo =
  | { state: "read"; complete: boolean }
  | { state: "notGithub" }
  | { state: "failed"; title: string; action: string; offline: boolean };

/** Mirrors `sources::branches::Fetched`: when the repository last fetched. */
export type Fetched = { kind: "never" } | { kind: "at"; at: number } | { kind: "unknown" };

export type BranchesInfo =
  | {
      state: "ok";
      list: {
        bases: Bases;
        branches: Branch[];
        unparsed: number;
        /** Any GitHub (origin) branch is known. */
        githubKnown: boolean;
        /** The working branch chosen for this repository, when it isn't
         * there any more (the default is used instead). */
        preferredMissing: string | null;
      };
      /** The working branch chosen for this repository (saved in Overlook's
       * settings), or null for the default: develop, else the default branch. */
      workingChoice: string | null;
      /** The GitHub side is as of this. */
      fetched: Fetched;
      mergedPrs: MergedPrsInfo;
      /** Unix seconds of this reading. */
      readAt: number;
    }
  | { state: "failed"; title: string; action: string };

const FIVE_MINUTES = 5 * 60_000;

export const branchesKey = (path: string) => ["branches", path] as const;

/** One repository's branches. Refreshed on F5, on focus when older than five
 * minutes, and after a fetch. */
export function useRepoBranches(path: string | null) {
  return useQuery({
    queryKey: branchesKey(path ?? ""),
    queryFn: () => call<BranchesInfo>("repo_branches", { path }),
    enabled: !!path,
    retry: false,
    staleTime: FIVE_MINUTES,
  });
}

/** Mirrors `commands::FetchInfo`. */
export type FetchInfo = { state: "done" } | { state: "failed"; title: string; action: string };

/** The Fetch button: `git fetch --quiet --prune --no-tags --no-auto-maintenance --no-recurse-submodules --refmap= origin +refs/heads/*:refs/remotes/origin/*`
 * for one repository (`core::policy::FETCH_ARGS`). Only the copies of its
 * GitHub branches (`refs/remotes/origin/*`) change, plus FETCH_HEAD and
 * downloaded objects. */
export function fetchRepo(path: string) {
  return call<FetchInfo>("repo_fetch", { path });
}

/** Remembers the branch this repository's branches are compared with, in
 * Overlook's own settings file (never in the repository). null goes back to
 * the default. Refused unless the branch exists in the repository. */
export function setWorkingBranch(path: string, branch: string | null) {
  return call<null>("repo_set_working_branch", { path, branch });
}
