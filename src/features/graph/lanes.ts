import type { GraphCommit, GraphRef } from "../../api/graph";

/** Horizontal space per lane and the row height, in SVG units (the SVG is
 * sized in rem, so it scales with the text). */
export const LANE = 14;
export const ROW = 28;
/** Lanes drawn before the rest are summed up as "+N". */
export const MAX_LANES = 10;

export const laneX = (lane: number) => LANE / 2 + 3 + lane * LANE;

/** The lines entering each row from the row above (`from` on that row,
 * `to` on this one), so each row draws its own top half and lines join at
 * the row boundary. */
export function incomingLines(
  commits: GraphCommit[],
): { from: number; to: number; color: number }[][] {
  return commits.map((_, i) =>
    i === 0
      ? []
      : (commits[i - 1]?.lines ?? []).map((l) => ({ from: l.from, to: l.to, color: l.color })),
  );
}

/** The short name a ref shows, and which branch name it stands for. The
 * reader sends GitHub branches by their name (`x`, shown as `origin/x`) and
 * the checked-out branch as one `head` ref with its name (`HEAD` only when
 * detached). */
export function refView(r: GraphRef): { text: string; branch: string | null } {
  if (r.kind === "github") {
    const branch = r.name.replace(/^origin\//, "");
    return { text: `origin/${branch}`, branch };
  }
  if (r.kind === "local") return { text: r.name, branch: r.name };
  if (r.kind === "head") {
    return r.name === "HEAD" ? { text: "HEAD", branch: null } : { text: r.name, branch: r.name };
  }
  return { text: r.name, branch: null };
}

/** The first commit (newest first) a branch name points at: this PC's copy
 * (local or checked out) or GitHub's; -1 when it's not in the loaded
 * commits. */
export function rowOfBranch(commits: GraphCommit[], branch: string): number {
  return commits.findIndex((c) => c.refs.some((r) => refView(r).branch === branch));
}

/** How many lanes to draw, and how many more there are. */
export function lanesShown(width: number): { drawn: number; hidden: number } {
  const drawn = Math.min(Math.max(width, 1), MAX_LANES);
  return { drawn, hidden: Math.max(width - MAX_LANES, 0) };
}
