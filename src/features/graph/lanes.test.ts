import { describe, expect, it } from "vitest";
import type { GraphCommit } from "../../api/graph";
import { incomingLines, lanesShown, MAX_LANES, refView, rowOfBranch } from "./lanes";

const commit = (over: Partial<GraphCommit>): GraphCommit => ({
  oid: "a".repeat(40),
  parents: [],
  author: "Octo Cat",
  at: 1767000000,
  subject: "Work",
  refs: [],
  lane: 0,
  color: 0,
  lines: [],
  merge: false,
  ...over,
});

describe("graph lanes", () => {
  it("each row draws the lines coming from the row above", () => {
    const rows = [
      commit({
        lines: [
          { from: 0, to: 0, color: 0 },
          { from: 0, to: 1, color: 2 },
        ],
      }),
      commit({ lane: 1, lines: [{ from: 1, to: 0, color: 2 }] }),
      commit({}),
    ];
    expect(incomingLines(rows)).toEqual([
      [],
      [
        { from: 0, to: 0, color: 0 },
        { from: 0, to: 1, color: 2 },
      ],
      [{ from: 1, to: 0, color: 2 }],
    ]);
  });

  it("names refs and finds a branch on this PC or GitHub", () => {
    // The reader's shape: GitHub branches by name, shown as origin/x.
    expect(refView({ name: "feature/x", kind: "github" })).toEqual({
      text: "origin/feature/x",
      branch: "feature/x",
    });
    // The checked-out branch is one head ref with its name; HEAD only when
    // detached.
    expect(refView({ name: "main", kind: "head" })).toEqual({ text: "main", branch: "main" });
    expect(refView({ name: "HEAD", kind: "head" })).toEqual({ text: "HEAD", branch: null });
    expect(refView({ name: "v1.2", kind: "tag" }).branch).toBeNull();
    const rows = [
      commit({ refs: [{ name: "main", kind: "head" }] }),
      commit({ refs: [{ name: "old/topic", kind: "github" }] }),
      commit({ refs: [{ name: "feature/y", kind: "local" }] }),
    ];
    expect(rowOfBranch(rows, "old/topic")).toBe(1);
    expect(rowOfBranch(rows, "main")).toBe(0);
    expect(rowOfBranch(rows, "feature/y")).toBe(2);
    expect(rowOfBranch(rows, "nope")).toBe(-1);
  });

  it("caps the lanes drawn and counts the rest", () => {
    expect(lanesShown(3)).toEqual({ drawn: 3, hidden: 0 });
    expect(lanesShown(0)).toEqual({ drawn: 1, hidden: 0 });
    expect(lanesShown(MAX_LANES + 4)).toEqual({ drawn: MAX_LANES, hidden: 4 });
  });
});
