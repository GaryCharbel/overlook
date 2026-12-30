import { describe, expect, it } from "vitest";
import type { Bases, Branch, Merged } from "../../api/branches";
import {
  filterBranches,
  mainLabel,
  mergedLabel,
  placeLabel,
  sortBranches,
  syncArrows,
  vsWorkingText,
  worktreeLabel,
} from "./words";

const bases: Bases = {
  workingName: "develop",
  workingRef: "refs/remotes/origin/develop",
  mainName: "main",
  mainRef: "refs/remotes/origin/main",
};

const br = (over: Partial<Branch> = {}): Branch => ({
  name: "feature/x",
  place: "both",
  vsGithub: { kind: "tracking", ahead: 0, behind: 0 },
  current: false,
  worktree: null,
  worktreeMissing: false,
  merged: { kind: "no" },
  reachedMain: false,
  vsWorking: { ahead: 2, behind: 1 },
  lastCommit: { at: 100, author: "Octo Cat", subject: "Add things" },
  ...over,
});

describe("branch words", () => {
  it("says where a branch lives, and never guesses without GitHub", () => {
    expect(placeLabel(br({ place: "github", vsGithub: null }), true).text).toBe("GitHub only");
    expect(placeLabel(br({ place: "local", vsGithub: { kind: "notTracking" } }), true).text).toBe(
      "This PC only",
    );
    const noGithub = placeLabel(br({ place: "local", vsGithub: { kind: "notTracking" } }), false);
    expect(noGithub.status).toBe("unknown");
    expect(noGithub.text).not.toMatch(/only/);
    expect(placeLabel(br({ place: "local", vsGithub: { kind: "gone" } }), true).status).toBe(
      "warning",
    );
    const ahead = br({ vsGithub: { kind: "tracking", ahead: 2, behind: 1 } });
    expect(placeLabel(ahead, true).tip).toMatch(/2 commits not pushed; 1 commit on GitHub/);
    expect(syncArrows(ahead)).toBe("↑2 ↓1");
    expect(syncArrows(br())).toBe("");
    // Not tracking GitHub's copy: unknown, never a quiet "in sync" Both.
    expect(placeLabel(br({ vsGithub: { kind: "notTracking" } }), true).status).toBe("unknown");
    expect(placeLabel(br(), true).status).toBeUndefined();
  });

  it("says every merged state in words, unknown never fine", () => {
    const all: Merged[] = [
      { kind: "base" },
      { kind: "noCommitsOfItsOwn" },
      { kind: "byAncestry" },
      { kind: "byPullRequest", number: 7 },
      { kind: "pullRequestDiffers", number: 7 },
      { kind: "no" },
      { kind: "unknown" },
    ];
    for (const m of all) {
      const l = mergedLabel(m, bases);
      expect(l.text.length, m.kind).toBeGreaterThan(0);
      expect(l.tip?.length ?? 0, m.kind).toBeGreaterThan(0);
    }
    expect(mergedLabel({ kind: "byPullRequest", number: 7 }, bases).text).toBe("Merged (PR #7)");
    expect(mergedLabel({ kind: "pullRequestDiffers", number: 7 }, bases).text).not.toMatch(
      /^Merged/,
    );
    expect(mergedLabel({ kind: "unknown" }, bases).status).toBe("unknown");
    expect(mergedLabel({ kind: "noCommitsOfItsOwn" }, bases).status).toBeUndefined();
  });

  it("main, ahead/behind and worktrees", () => {
    expect(mainLabel(br({ reachedMain: true }), bases)?.text).toBe("On main");
    expect(
      mainLabel(br({ reachedMain: null, merged: { kind: "byPullRequest", number: 3 } }), bases)
        ?.tip,
    ).toMatch(/can't be told/);
    expect(mainLabel(br(), { ...bases, workingRef: bases.mainRef })).toBeNull();
    // Not compared (not a pull request merge): unknown, not a quiet dash.
    expect(mainLabel(br({ reachedMain: null }), bases)?.status).toBe("unknown");
    expect(vsWorkingText(br())).toBe("↑2 ↓1");
    expect(vsWorkingText(br({ vsWorking: { ahead: 0, behind: 0 } }))).toBe("even");
    expect(vsWorkingText(br({ vsWorking: null }))).toBe("");
    expect(worktreeLabel(br({ worktree: "C:/Work/app-wip" }))?.text).toBe("open in app-wip");
    const gone = worktreeLabel(br({ worktree: "C:\\Work\\app-old\\", worktreeMissing: true }));
    expect(gone?.text).toBe("app-old (missing)");
    expect(gone?.tip).toMatch(/git worktree prune/);
  });

  it("filters and sorts", () => {
    const list = [
      br({
        name: "b-merged",
        merged: { kind: "byAncestry" },
        lastCommit: { at: 300, author: "A", subject: "x" },
      }),
      br({ name: "a-local", place: "local", worktree: "C:/w", vsWorking: { ahead: 5, behind: 0 } }),
      br({
        name: "c-unknown",
        lastCommit: { at: null, author: "B", subject: "fix login" },
        vsWorking: null,
      }),
    ];
    const f = { query: "", place: "all" as const, notMerged: false, inWorktree: false };
    expect(filterBranches(list, { ...f, place: "local" }).map((b) => b.name)).toEqual(["a-local"]);
    expect(filterBranches(list, { ...f, notMerged: true }).map((b) => b.name)).toEqual([
      "a-local",
      "c-unknown",
    ]);
    expect(filterBranches(list, { ...f, inWorktree: true }).map((b) => b.name)).toEqual([
      "a-local",
    ]);
    expect(filterBranches(list, { ...f, query: "LOGIN" }).map((b) => b.name)).toEqual([
      "c-unknown",
    ]);
    expect(sortBranches(list, "name", "asc").map((b) => b.name)).toEqual([
      "a-local",
      "b-merged",
      "c-unknown",
    ]);
    // Newest first; unknown dates last either way.
    expect(sortBranches(list, "updated", "desc").map((b) => b.name)).toEqual([
      "b-merged",
      "a-local",
      "c-unknown",
    ]);
    expect(sortBranches(list, "updated", "asc").at(-1)?.name).toBe("c-unknown");
    expect(sortBranches(list, "ahead", "desc")[0]?.name).toBe("a-local");
  });
});
