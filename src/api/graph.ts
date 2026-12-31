import { keepPreviousData, useQuery } from "@tanstack/react-query";
import type { Fetched } from "./branches";
import { call } from "./core";

/** Mirrors the `repo_graph` reply in Rust. */
export type RefKind = "local" | "github" | "head" | "tag";

export interface GraphRef {
  name: string;
  kind: RefKind;
}

/** A line leaving this row: from column `from` here to column `to` on the
 * next row. `color` is a palette index 0..7. */
export interface GraphLine {
  from: number;
  to: number;
  color: number;
}

export interface GraphCommit {
  oid: string;
  parents: string[];
  author: string;
  /** Unix seconds, null when Git didn't say. */
  at: number | null;
  subject: string;
  refs: GraphRef[];
  /** The commit's column. */
  lane: number;
  color: number;
  lines: GraphLine[];
  merge: boolean;
}

export type GraphInfo =
  | {
      state: "ok";
      graph: {
        /** Newest first. */
        commits: GraphCommit[];
        /** How many columns the layout uses. */
        width: number;
        /** More commits exist than were read. */
        more: boolean;
        /** Lines from Git that couldn't be read. */
        unparsed: number;
      };
      /** The GitHub copies (`origin/…` labels) are as of this. */
      fetched: Fetched;
      /** Unix seconds of this reading. */
      readAt: number;
    }
  | { state: "failed"; title: string; action: string };

/** Commits read at a time (decision 14). */
export const GRAPH_PAGE = 300;

/** The most commits one read returns: mirrors `GRAPH_MAX` in
 * src-tauri/src/commands.rs (repo_graph clamps its limit to it). */
export const GRAPH_MAX = 3000;

export const graphKey = (path: string, limit: number) => ["graph", path, limit] as const;

/** One repository's commit graph, the newest `limit` commits. The previous
 * page stays on screen while "Show more" reads the next. */
export function useRepoGraph(path: string | null, limit: number) {
  return useQuery({
    queryKey: graphKey(path ?? "", limit),
    queryFn: () => call<GraphInfo>("repo_graph", { path, limit }),
    enabled: !!path,
    retry: false,
    staleTime: 5 * 60_000,
    // Only the same repository's previous page: never another repository's
    // graph while a newly picked one is read.
    placeholderData: (prev, prevQuery) =>
      prevQuery?.queryKey[1] === (path ?? "") ? keepPreviousData(prev) : undefined,
  });
}
