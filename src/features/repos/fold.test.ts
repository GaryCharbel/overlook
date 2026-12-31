import { describe, expect, it } from "vitest";
import type { RepoEntry } from "../../api/repos";
import type { StatusReading } from "../../api/status";
import { foldWorktrees, githubPaths, needsAttention, worktreesLabel } from "./fold";

const repo = (name: string, over: Partial<RepoEntry> = {}): RepoEntry => ({
  path: `C:\\Sample\\${name}`,
  name,
  kind: "main",
  folder: "C:\\Sample",
  main: null,
  worktrees: 0,
  ...over,
});

describe("folding worktrees into their repository", () => {
  it("folds worktrees whose repository is listed, keeps the others", () => {
    const app = repo("app", { worktrees: 3 });
    const wt = repo("app-wip", { kind: "worktree", main: "C:/sample/APP" });
    const orphan = repo("lib-wip", { kind: "worktree", main: "D:/elsewhere/lib" });
    const unknownMain = repo("x-wip", { kind: "worktree", main: null });
    const { shown, worktreesOf } = foldWorktrees([app, wt, orphan, unknownMain]);
    expect(shown.map((r) => r.name)).toEqual(["app", "lib-wip", "x-wip"]);
    expect(worktreesOf.get(app.path)?.map((r) => r.name)).toEqual(["app-wip"]);
  });

  it("counts every registered worktree and says which are shown below", () => {
    const app = repo("app", { worktrees: 3 });
    const wt = repo("app-wip", { kind: "worktree" });
    const ok = repo("app-ok", { kind: "worktree" });
    const label = worktreesLabel(app, [wt, ok], ["app-wip"], []);
    expect(label?.text).toBe("+3 worktrees");
    expect(label?.tip).toMatch(/Nothing to look at in: app-ok/);
    expect(label?.tip).toMatch(/Shown below because they need a look: app-wip/);
    expect(label?.tip).toMatch(/1 more isn't listed here/);
    // Not read yet is never "nothing to look at".
    const checking = worktreesLabel(app, [wt], [], ["app-wip"])?.tip ?? "";
    expect(checking).toMatch(/Not read yet: app-wip/);
    expect(checking).not.toMatch(/Nothing to look at/);
    expect(worktreesLabel(repo("one", { worktrees: 1 }), [], [], [])?.text).toBe("+1 worktree");
    expect(worktreesLabel(repo("none"), [], [], [])).toBeNull();
  });

  it("issue #50: worktrees whose status couldn't be read are named, not called pending", () => {
    const app = repo("app", { worktrees: 2 });
    const wip = repo("app-wip", { kind: "worktree" });
    const ok = repo("app-ok", { kind: "worktree" });
    const tip = worktreesLabel(app, [wip, ok], [], [], ["app-wip", "app-ok"])?.tip ?? "";
    expect(tip).toBe("Couldn't be read: app-wip, app-ok.");
    expect(tip).not.toMatch(/Not read yet|Nothing to look at/);
  });

  it("issue #51: GitHub is read for listed repositories, not their folded worktrees", () => {
    const app = repo("app", { worktrees: 1 });
    const wt = repo("app-wip", { kind: "worktree", main: app.path });
    const orphan = repo("lib-wip", { kind: "worktree", main: "D:/elsewhere/lib" });
    expect(githubPaths([app, wt, orphan])).toEqual([app.path, orphan.path]);
  });

  it("review finding on PR #46: a worktree's problems are never folded away", () => {
    const status = (over: object = {}): StatusReading => ({
      state: "ok",
      status: {
        head: { kind: "branch", name: "wip", oid: "0".repeat(40) },
        upstream: { name: "origin/wip", ahead: 0, behind: 0, gone: false },
        changedEntries: 0,
        staged: 0,
        unstaged: 0,
        untrackedItems: 0,
        conflicted: 0,
        stashes: 0,
        reliable: true,
        ...over,
      },
    });
    expect(needsAttention(status())).toBe(false);
    expect(needsAttention(status({ upstream: null }))).toBe(false);
    expect(needsAttention(undefined)).toBe(false);
    expect(needsAttention({ state: "failed", title: "t", action: "a" })).toBe(true);
    expect(needsAttention(status({ changedEntries: 1 }))).toBe(true);
    expect(needsAttention(status({ conflicted: 1 }))).toBe(true);
    expect(needsAttention(status({ reliable: false }))).toBe(true);
    for (const upstream of [
      { name: "origin/wip", ahead: 0, behind: 0, gone: true },
      { name: "origin/wip", ahead: 2, behind: 0, gone: false },
      { name: "origin/wip", ahead: 0, behind: 1, gone: false },
      { name: "origin/wip", ahead: null, behind: null, gone: false },
    ]) {
      expect(needsAttention(status({ upstream })), JSON.stringify(upstream)).toBe(true);
    }
  });
});
