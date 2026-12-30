import { describe, expect, it } from "vitest";
import type { RepoEntry } from "../../api/repos";
import { foldWorktrees, worktreesLabel } from "./fold";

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

  it("counts every registered worktree and never hides their changes", () => {
    const app = repo("app", { worktrees: 3 });
    const wt = repo("app-wip", { kind: "worktree" });
    const label = worktreesLabel(app, [wt], ["app-wip"]);
    expect(label?.text).toBe("+3 worktrees · 1 with changes");
    expect(label?.attention).toBe(true);
    expect(label?.tip).toMatch(/In your folders: app-wip/);
    expect(label?.tip).toMatch(/2 more are outside your folders/);
    expect(label?.tip).toMatch(/Uncommitted changes in: app-wip/);
    expect(worktreesLabel(repo("one", { worktrees: 1 }), [], [])?.text).toBe("+1 worktree");
    expect(worktreesLabel(repo("none"), [], [])).toBeNull();
  });
});
