import { describe, expect, it } from "vitest";
import type { Blocker, GithubInfo, LastGood, PullRequest, Unclear } from "../../api/github";
import type { RepoEntry } from "../../api/repos";
import { collect, group } from "./rows";
import { blockerReason, checksLabel, isMine, matches, reasons, unclearReason } from "./words";

const pr = (over: Partial<PullRequest> = {}): PullRequest => ({
  number: 7,
  title: "Add search",
  url: "https://github.com/octo-org/app/pull/7",
  head: "feature/search",
  base: "main",
  author: "octocat",
  authorIsBot: false,
  draft: false,
  updatedAt: "2026-12-29T10:00:00Z",
  checks: { passed: 2, failed: 0, running: 0, unknown: 0, failedNames: [] },
  blockers: [],
  unclear: [],
  state: "ready",
  ...over,
});

describe("plain words", () => {
  it("says every blocker with its branch names and names failed checks", () => {
    const failing = pr({
      checks: { passed: 1, failed: 7, running: 0, unknown: 0, failedNames: ["lint", "e2e"] },
    });
    const all: Blocker["kind"][] = [
      "draft",
      "conflicts",
      "checksFailing",
      "changesRequested",
      "reviewRequired",
      "behindBase",
      "checksRunning",
      "blockedByRules",
    ];
    for (const kind of all) {
      const r = blockerReason({ kind } as Blocker, failing);
      expect(r.text.length, kind).toBeGreaterThan(0);
      expect(r.tip.length, kind).toBeGreaterThan(r.text.length);
    }
    expect(blockerReason({ kind: "conflicts" }, failing).text).toBe("Conflicts with main");
    expect(blockerReason({ kind: "behindBase" }, failing).text).toBe("Behind main");
    // Every known name stays in the row; the tooltip says what to do.
    const three = pr({
      checks: { passed: 0, failed: 3, running: 0, unknown: 0, failedNames: ["a", "b", "c"] },
    });
    expect(blockerReason({ kind: "checksFailing" }, three).text).toBe("Failing: a, b, c");
    expect(blockerReason({ kind: "checksFailing" }, three).tip).toMatch(/^Failed: a, b, c\./);
    expect(blockerReason({ kind: "checksFailing" }, failing).text).toBe("7 failing: lint, e2e…");
    expect(blockerReason({ kind: "blockedByRules" }, failing).tip).toMatch(/required check/);
  });

  it("never says anything unclear is fine", () => {
    const all: Unclear[] = [
      { kind: "stillChecking" },
      { kind: "checksUnknown" },
      { kind: "checksNotListed" },
      { kind: "unrecognised", field: "reviewDecision", value: "SOMETHING_NEW" },
    ];
    for (const u of all) {
      const r = unclearReason(u);
      expect(r.status, u.kind).toBe("unknown");
      expect(r.text).not.toMatch(/ready|fine|passed/i);
    }
    expect(unclearReason({ kind: "stillChecking" }).text).toBe("GitHub is still checking");
    expect(
      unclearReason({ kind: "unrecognised", field: "reviewDecision", value: "SOMETHING_NEW" }).tip,
    ).toContain('"SOMETHING_NEW"');
  });

  it("lists known blockers before what couldn't be told", () => {
    const said = reasons(
      pr({
        state: "blocked",
        blockers: [{ kind: "checksFailing" }],
        unclear: [{ kind: "stillChecking" }],
        checks: { passed: 0, failed: 1, running: 0, unknown: 0, failedNames: ["ci"] },
      }),
    );
    expect(said.map((r) => r.text)).toEqual(["Failing: ci", "GitHub is still checking"]);
  });

  it("labels checks worst first", () => {
    const c = (passed: number, failed: number, running: number, unknown: number) =>
      checksLabel({ passed, failed, running, unknown, failedNames: [] });
    expect(c(0, 0, 0, 0)).toBeNull();
    expect(c(3, 1, 1, 1)).toEqual({ text: "1 of 6 checks failed", status: "failed" });
    expect(c(3, 0, 1, 1)?.status).toBe("running");
    expect(c(3, 0, 0, 1)?.status).toBe("unknown");
    expect(c(1, 0, 0, 0)?.text).toBe("Check passed");
    expect(c(4, 0, 0, 0)?.text).toBe("All 4 checks passed");
  });

  it("searches what a row shows and picks out your own", () => {
    const p = pr();
    expect(matches(p, "app", "")).toBe(true);
    expect(matches(p, "app", "SEARCH main")).toBe(true);
    expect(matches(p, "app", "#7")).toBe(true);
    expect(matches(p, "app", "octocat")).toBe(true);
    expect(matches(p, "app", "search nothing")).toBe(false);
    expect(isMine(p, "OctoCat")).toBe(true);
    expect(isMine(p, null)).toBe(false);
    expect(isMine(pr({ author: "" }), "")).toBe(false);
  });
});

describe("collecting rows", () => {
  const repo = (name: string): RepoEntry => ({
    path: `C:\\Sample\\${name}`,
    name,
    kind: "main",
    folder: "C:\\Sample",
  });
  // Named after its first pull request, so sample repositories differ.
  const ok = (pulls: PullRequest[], more = false): Extract<GithubInfo, { state: "ok" }> => ({
    state: "ok",
    repo: { owner: "octo-org", name: `repo-${pulls[0]?.number ?? 0}` },
    prs: { open: pulls.length, more, drafts: 0, failing: 0, running: 0, unknown: 0 },
    pulls,
  });
  const offline: GithubInfo = {
    state: "failed",
    title: "Couldn't reach GitHub",
    action: "Check your connection.",
    offline: true,
  };

  it("keeps old rows for offline repositories, marked, and lists other failures", () => {
    const repos = ["a", "b", "c", "d", "e"].map(repo);
    const [a, b, c3, d] = repos.map((r) => r.path) as [string, string, string, string];
    const byPath = new Map<string, GithubInfo>([
      [a, ok([pr({ number: 1 })], true)],
      [b, offline],
      [c3, offline],
      [d, { state: "notGithub" }],
    ]);
    const lastGood = new Map<string, LastGood>([
      [b, { info: ok([pr({ number: 2 })]), at: 1767000000 }],
    ]);
    const c = collect(repos, byPath, lastGood);
    expect(c.rows.map((r) => [r.repo, r.pr.number, r.staleFrom])).toEqual([
      ["a", 1, undefined],
      ["b", 2, 1767000000],
    ]);
    expect(c.failed.map((f) => f.repos.map((r) => r.name))).toEqual([["c"]]);
    expect(c.truncated).toEqual(["a"]);
    expect(c.onGithub).toBe(3);
  });

  it("lists a GitHub repository checked out twice once, under its main checkout", () => {
    const wt: RepoEntry = { ...repo("app-wt"), kind: "worktree" };
    const main = repo("app");
    const info = ok([pr({ number: 1 })]);
    const c = collect(
      [wt, main],
      new Map<string, GithubInfo>([
        [wt.path, info],
        [main.path, info],
      ]),
      new Map(),
    );
    expect(c.rows.map((r) => r.repo)).toEqual(["app"]);
  });

  it("prefers a fresh reading over an old one, groups same failures, ignores old data for other failures", () => {
    const main = repo("app");
    const wt: RepoEntry = { ...repo("app-wt"), kind: "worktree" };
    const fresh = ok([pr({ number: 9 })]);
    // Main checkout offline with old rows; the worktree read fresh.
    let c = collect(
      [main, wt],
      new Map<string, GithubInfo>([
        [main.path, offline],
        [wt.path, fresh],
      ]),
      new Map([[main.path, { info: fresh, at: 1 }]]),
    );
    expect(c.rows.map((r) => [r.repo, r.staleFrom])).toEqual([["app-wt", undefined]]);
    // Signed out everywhere: one line naming every repository.
    const signedOut: GithubInfo = {
      state: "failed",
      title: "The GitHub CLI isn't signed in",
      action: "Run `gh auth login`.",
      offline: false,
    };
    c = collect(
      [repo("x"), repo("y")],
      new Map<string, GithubInfo>([
        [repo("x").path, signedOut],
        [repo("y").path, signedOut],
      ]),
      // A non-offline failure doesn't fall back to old rows.
      new Map([[repo("x").path, { info: fresh, at: 1 }]]),
    );
    expect(c.rows).toEqual([]);
    expect(c.failed.map((f) => f.repos.map((r) => r.name))).toEqual([["x", "y"]]);
  });

  it("groups by state, unclear apart from ready, newest first", () => {
    const rows = [
      pr({ number: 1, state: "ready", updatedAt: "2026-12-01T00:00:00Z" }),
      pr({ number: 2, state: "unclear" }),
      pr({ number: 3, state: "ready", updatedAt: "2026-12-20T00:00:00Z" }),
      pr({ number: 4, state: "draft" }),
      pr({ number: 5, state: "blocked" }),
    ].map((p) => ({ pr: p, repo: "app", repoPath: "C:\\Sample\\app" }));
    const g = group(rows);
    expect(g.ready.map((r) => r.pr.number)).toEqual([3, 1]);
    expect(g.unclear.map((r) => r.pr.number)).toEqual([2]);
    expect(g.blocked.map((r) => r.pr.number)).toEqual([5]);
    expect(g.draft.map((r) => r.pr.number)).toEqual([4]);
  });
});
