import { expect, test, type Page } from "@playwright/test";

// Sample data only: never real repositories or accounts.
const ALL_GOOD = {
  git: { state: "ok", label: "Git 2.51.1" },
  gh: { state: "ok", label: "GitHub CLI 2.92.0" },
  signIn: { state: "ok", label: "Signed in as octo-sample" },
  login: "octo-sample",
  checkedAt: 1767000000,
};

const PROBLEMS = {
  git: { state: "ok", label: "Git 2.51.1" },
  gh: {
    state: "warning",
    title: "The GitHub CLI isn't installed",
    action: "Install it from cli.github.com and run `gh auth login`. Local data works without it.",
  },
  signIn: {
    state: "unknown",
    title: "Can't check the GitHub sign-in without the GitHub CLI",
    action: "Install the GitHub CLI first. Local data works without it.",
  },
  checkedAt: 1767000000,
};

type Reply = { ok: unknown } | { err: string } | "never";

const SAMPLE_FOLDERS = [
  { path: "C:\\Users\\Sample\\Desktop", state: "ok" },
  { path: "D:\\code\\work-in-progress-projects-with-a-long-folder-name", state: "ok" },
  { path: "E:\\Projects", state: "missing" },
  { path: "\\\\nas\\repos", state: "unreachable" },
];

const SAMPLE_REPOS = {
  repos: [
    ["api-gateway", "main"],
    ["design-system", "main"],
    ["design-system-feature-a-very-long-worktree-folder-name", "worktree"],
    ["mobile-app", "main"],
    ["notes", "main"],
    ["website", "main"],
  ].map(([name, kind]) => ({
    path: `C:\\Users\\Sample\\Desktop\\${name}`,
    name,
    kind,
    folder: "C:\\Users\\Sample\\Desktop",
    // The worktree belongs to design-system, which has one more elsewhere.
    main: kind === "worktree" ? "C:/Users/Sample/Desktop/design-system" : null,
    worktrees: name === "design-system" ? 2 : 0,
  })),
  problems: [],
  truncated: [],
  folders: 1,
  scannedAt: 1767000000,
};

const st = (over: object) => ({
  head: { kind: "branch", name: "main", oid: "0123456789abcdef0123456789abcdef01234567" },
  upstream: { name: "origin/main", ahead: 0, behind: 0, gone: false },
  changedEntries: 0,
  staged: 0,
  unstaged: 0,
  untrackedItems: 0,
  conflicted: 0,
  stashes: 0,
  reliable: true,
  ...over,
});
const SAMPLE_STATUS_BY_NAME: Record<string, object> = {
  "api-gateway": { state: "ok", status: st({}) },
  "design-system": {
    state: "ok",
    status: st({
      head: { kind: "branch", name: "feature/tokens", oid: "1".repeat(40) },
      upstream: { name: "origin/feature/tokens", ahead: 2, behind: 1, gone: false },
      changedEntries: 3,
      unstaged: 3,
      untrackedItems: 1,
    }),
  },
  "design-system-feature-a-very-long-worktree-folder-name": {
    state: "ok",
    status: st({
      head: { kind: "branch", name: "fix/old-button", oid: "2".repeat(40) },
      upstream: { name: "origin/fix/old-button", ahead: null, behind: null, gone: true },
    }),
  },
  "mobile-app": {
    state: "ok",
    status: st({
      head: { kind: "branch", name: "spike/offline-mode", oid: "3".repeat(40) },
      upstream: null,
      stashes: 1,
    }),
  },
  notes: { state: "ok", status: st({ conflicted: 2, changedEntries: 1, staged: 1 }) },
  website: {
    state: "failed",
    title: "Git won't read this repository because another Windows user owns the folder",
    action:
      "If you trust it, run `git config --global --add safe.directory <this folder>` in a terminal, then press Scan again.",
  },
};

type SamplePull = Record<string, unknown>;
const samplePull = (number: number, title: string, over: SamplePull = {}): SamplePull => ({
  number,
  title,
  url: `https://github.com/octo-org/sample/pull/${number}`,
  head: "feature/sample",
  base: "main",
  author: "octo-sample",
  authorIsBot: false,
  draft: false,
  updatedAt: `2026-12-${String(10 + (number % 18)).padStart(2, "0")}T10:00:00Z`,
  checks: { passed: 4, failed: 0, running: 0, unknown: 0, failedNames: [] },
  blockers: [],
  unclear: [],
  state: "ready",
  ...over,
});
const DESIGN_PULLS = [
  samplePull(41, "Tokens for the new colour scale", {
    head: "feature/colour-scale",
    author: "teammate-one",
    state: "blocked",
    blockers: [{ kind: "checksFailing" }, { kind: "behindBase" }],
    checks: {
      passed: 3,
      failed: 7,
      running: 0,
      unknown: 0,
      failedNames: [
        "lint",
        "visual-tests",
        "build (windows-latest, stable, release)",
        "build (windows-latest, beta, debug)",
        "integration (sample-project-with-a-long-name)",
      ],
    },
  }),
  samplePull(38, "Rework the button focus ring for high contrast themes", {
    head: "fix/focus-ring-high-contrast-themes",
    state: "blocked",
    blockers: [{ kind: "conflicts" }, { kind: "changesRequested" }],
  }),
  samplePull(44, "Date picker keyboard support", {
    head: "feature/date-picker-keys",
    state: "blocked",
    blockers: [{ kind: "checksRunning" }],
    checks: { passed: 2, failed: 0, running: 2, unknown: 0, failedNames: [] },
  }),
  samplePull(43, "Icon set refresh", {
    head: "feature/icons",
    state: "unclear",
    unclear: [{ kind: "stillChecking" }],
  }),
  samplePull(40, "Document spacing tokens", { head: "docs/spacing" }),
  samplePull(45, "Bump the build tooling", {
    head: "deps/build-tooling",
    author: "app/dependabot",
    authorIsBot: true,
    state: "draft",
    draft: true,
    blockers: [{ kind: "draft" }],
    checks: { passed: 0, failed: 0, running: 0, unknown: 0, failedNames: [] },
  }),
];
const pr = (open: number, failing = 0, running = 0, drafts = 0, pulls: SamplePull[] = []) => ({
  state: "ok",
  repo: { owner: "octo-org", name: `sample-${open}-${pulls.length}` },
  prs: { open, more: false, drafts, failing, running, unknown: 0 },
  pulls,
});
const SAMPLE_GITHUB_BY_NAME: Record<string, object> = {
  "api-gateway": pr(0),
  "design-system": pr(6, 1, 1, 1, DESIGN_PULLS),
  "design-system-feature-a-very-long-worktree-folder-name": pr(6, 1, 1, 1, DESIGN_PULLS),
  "mobile-app": { state: "notGithub" },
  notes: {
    state: "failed",
    title: "Couldn't reach GitHub",
    action: "Check your connection; Overlook tries again in a few minutes, or press F5 to refresh.",
    offline: true,
  },
  website: pr(1, 0, 0, 0, [
    samplePull(7, "Contact form sends a copy to the sender", {
      head: "feature/contact-copy",
      state: "blocked",
      blockers: [{ kind: "reviewRequired" }],
    }),
  ]),
};

const SAMPLE_BRANCHES = (() => {
  const b = (over: Record<string, unknown>) => ({
    name: "feature/x",
    place: "both",
    vsGithub: { kind: "tracking", ahead: 0, behind: 0 },
    current: false,
    worktree: null,
    worktreeMissing: false,
    merged: { kind: "no" },
    reachedMain: false,
    vsWorking: { ahead: 2, behind: 1 },
    lastCommit: { at: 1766990000, author: "octo-sample", subject: "Work in progress" },
    ...over,
  });
  return {
    state: "ok",
    list: {
      bases: {
        workingName: "develop",
        workingRef: "refs/remotes/origin/develop",
        mainName: "main",
        mainRef: "refs/remotes/origin/main",
      },
      unparsed: 0,
      githubKnown: true,
      branches: [
        b({
          name: "develop",
          merged: { kind: "base" },
          current: true,
          vsWorking: null,
          reachedMain: null,
          lastCommit: { at: 1767000000, author: "octo-sample", subject: "Merge the colour scale" },
        }),
        b({
          name: "feature/colour-scale",
          vsGithub: { kind: "tracking", ahead: 2, behind: 0 },
          vsWorking: { ahead: 5, behind: 0 },
          lastCommit: {
            at: 1766995000,
            author: "teammate-one",
            subject: "Tokens for the new colour scale",
          },
        }),
        b({
          name: "fix/focus-ring-high-contrast-themes",
          place: "local",
          vsGithub: { kind: "notTracking" },
          worktree: "C:/Users/Sample/Desktop/design-system-focus",
          vsWorking: { ahead: 3, behind: 4 },
          lastCommit: {
            at: 1766980000,
            author: "octo-sample",
            subject: "Rework the button focus ring for high contrast themes",
          },
        }),
        b({
          name: "feat/date-picker-keys",
          place: "github",
          vsGithub: null,
          merged: { kind: "byPullRequest", number: 44 },
          reachedMain: null,
          vsWorking: { ahead: 3, behind: 9 },
          lastCommit: {
            at: 1766900000,
            author: "teammate-two",
            subject: "Date picker keyboard support",
          },
        }),
        b({
          name: "fix/old-button",
          place: "local",
          vsGithub: { kind: "gone" },
          merged: { kind: "byAncestry" },
          reachedMain: true,
          vsWorking: { ahead: 0, behind: 12 },
          lastCommit: { at: 1766500000, author: "octo-sample", subject: "Fix the old button" },
        }),
        b({
          name: "spike/icons",
          place: "local",
          vsGithub: { kind: "notTracking" },
          worktree: "C:/Users/Sample/Desktop/design-system-icons",
          worktreeMissing: true,
          merged: { kind: "pullRequestDiffers", number: 31 },
          reachedMain: null,
          vsWorking: { ahead: 1, behind: 20 },
          lastCommit: { at: 1766400000, author: "octo-sample", subject: "Icon experiments" },
        }),
        b({
          name: "main",
          merged: { kind: "base" },
          vsWorking: null,
          reachedMain: null,
          lastCommit: { at: 1766300000, author: "octo-sample", subject: "Release 1.4" },
        }),
      ],
    },
    fetched: { kind: "at", at: 1766990000 },
    mergedPrs: { state: "read", complete: true },
    readAt: 1767000000,
  };
})();

/** A sample history: develop with a merged feature branch, a GitHub-only
 * branch that joins later, a tag, 25 commits (sample names only). */
const SAMPLE_GRAPH = (() => {
  const subjects = [
    "Merge feature/date-picker into develop",
    "Date picker: arrow keys move by day",
    "Date picker: Page Up and Down move by month",
    "Date picker: announce the chosen date",
    "Date picker: keyboard support",
    "Start the date picker keyboard work",
    "Tokens for the new colour scale",
    "Fix the focus ring in high contrast themes",
    "Icons: draft of the refreshed set",
    "Icons: tune stroke widths",
    "Icons: start the refresh",
    "Document spacing tokens",
    "Bump the build tooling",
    "Release 1.4",
    "Button: loading state",
    "Release 1.3",
    "Tooltip: escape closes it",
    "Card: elevated variant",
    "Table: sticky header",
    "Table: dense rows",
    "Badge: neutral tone",
    "Select: keyboard search",
    "Dialog: trap focus",
    "Toast: auto-dismiss",
    "First public version",
  ];
  const oid = (i: number) => `${(0xa1b2c3 + i * 7919).toString(16)}`.padEnd(40, "0");
  return {
    state: "ok",
    graph: {
      commits: subjects.map((subject, i) => {
        const lane = i >= 1 && i <= 5 ? 1 : i >= 8 && i <= 10 ? 2 : 0;
        const lines =
          i === 0
            ? [
                { from: 0, to: 0, color: 0 },
                { from: 0, to: 1, color: 1 },
              ]
            : i <= 4
              ? [
                  { from: 0, to: 0, color: 0 },
                  { from: 1, to: 1, color: 1 },
                ]
              : i === 5
                ? [
                    { from: 0, to: 0, color: 0 },
                    { from: 1, to: 0, color: 1 },
                  ]
                : i === 8 || i === 9
                  ? [
                      { from: 0, to: 0, color: 0 },
                      { from: 2, to: 2, color: 2 },
                    ]
                  : i === 10
                    ? [
                        { from: 0, to: 0, color: 0 },
                        { from: 2, to: 0, color: 2 },
                      ]
                    : i === subjects.length - 1
                      ? []
                      : [{ from: 0, to: 0, color: 0 }];
        const refs =
          i === 0
            ? [
                { name: "develop", kind: "head" },
                { name: "develop", kind: "github" },
              ]
            : i === 1
              ? [
                  { name: "feature/date-picker", kind: "local" },
                  { name: "feature/date-picker", kind: "github" },
                ]
              : i === 8
                ? [{ name: "spike/icons", kind: "github" }]
                : i === 13
                  ? [
                      { name: "main", kind: "local" },
                      { name: "main", kind: "github" },
                      { name: "v1.4", kind: "tag" },
                    ]
                  : i === 15
                    ? [{ name: "v1.3", kind: "tag" }]
                    : [];
        return {
          oid: oid(i),
          parents: i === 0 ? [oid(6), oid(1)] : i === subjects.length - 1 ? [] : [oid(i + 1)],
          author: i % 3 === 0 ? "teammate-one" : "octo-sample",
          at: 1767000000 - i * 5400,
          subject,
          refs,
          lane,
          color: lane,
          lines,
          merge: i === 0,
        };
      }),
      width: 3,
      more: true,
      unparsed: 0,
    },
    fetched: { kind: "at", at: 1766990000 },
    readAt: 1767003600,
  };
})();

async function open(
  page: Page,
  reply: Reply,
  opts: {
    theme?: string;
    text?: string;
    folders?: unknown[];
    repos?: unknown;
    screen?: "setup" | "repos" | "pulls" | "branches" | "graph";
  } = {},
) {
  await page.addInitScript(
    ({ reply, theme, folders, repos, statusByName, githubByName, branches, graph }) => {
      if (!localStorage.getItem("overlook.theme")) localStorage.setItem("overlook.theme", theme);
      const w = window as unknown as Record<string, unknown>;
      w.__calls = [];
      w.__TAURI_INTERNALS__ = {
        invoke: (cmd: string) => {
          (w.__calls as string[]).push(cmd);
          if (cmd === "folders_list") return Promise.resolve(folders);
          if (cmd === "repos_discover") return Promise.resolve(repos);
          if (cmd === "repos_github") {
            const list = (repos as { repos: { path: string; name: string }[] }).repos;
            return Promise.resolve({
              repos: list.map((r) => ({ path: r.path, github: githubByName[r.name] })),
              fetchedAt: 1767000000,
            });
          }
          if (cmd === "repos_status") {
            const list = (repos as { repos: { path: string; name: string }[] }).repos;
            return Promise.resolve({
              repos: list.map((r) => ({ path: r.path, reading: statusByName[r.name] })),
              checkedAt: 1767000000,
            });
          }
          if (cmd === "pull_open") return Promise.resolve(null);
          if (cmd === "repo_branches") return Promise.resolve(branches);
          if (cmd === "repo_graph") return Promise.resolve(graph);
          if (cmd === "repo_fetch") return Promise.resolve({ state: "done" });
          if (cmd !== "tools_status") return Promise.reject(`unexpected command ${cmd}`);
          return reply === "never"
            ? new Promise(() => {})
            : "ok" in reply
              ? Promise.resolve(reply.ok)
              : Promise.reject(reply.err);
        },
        transformCallback: () => 0,
      };
    },
    {
      reply,
      theme: opts.theme ?? "dark",
      folders: opts.folders ?? SAMPLE_FOLDERS,
      repos: opts.repos ?? SAMPLE_REPOS,
      statusByName: SAMPLE_STATUS_BY_NAME,
      githubByName: SAMPLE_GITHUB_BY_NAME,
      branches: SAMPLE_BRANCHES,
      graph: SAMPLE_GRAPH,
    },
  );
  if (opts.text) {
    // Large text is part of the page from its first byte, as Windows text
    // scaling would be: setting it later raced the first layout on slow CI.
    const size = opts.text;
    await page.route("/", async (route) => {
      const res = await route.fetch();
      const html = (await res.text()).replace(
        "<head>",
        `<head><style>html { font-size: ${size}; }</style>`,
      );
      await route.fulfill({ response: res, body: html });
    });
  }
  await page.goto("/");
  if ((opts.screen ?? "setup") === "setup") {
    await page.getByRole("button", { name: "Setup" }).click();
  } else if (opts.screen === "pulls") {
    await page.getByRole("button", { name: "Pull requests" }).click();
  } else if (opts.screen === "branches") {
    await page.getByRole("button", { name: "Branches", exact: true }).click();
  } else if (opts.screen === "graph") {
    await page.getByRole("button", { name: "Graph", exact: true }).click();
  }
}

/**
 * Fails if any visible element sticks out of the window or out of the
 * content area. Measures boxes, so content clipped by overflow:hidden is
 * caught too.
 */
async function expectNoOverflow(page: Page) {
  const out = await page.evaluate(() => {
    const vw = document.documentElement.clientWidth;
    const content = document.querySelector(".content")!.getBoundingClientRect();
    const bad: string[] = [];
    for (const el of document.querySelectorAll<HTMLElement>(".app *")) {
      const r = el.getBoundingClientRect();
      if (
        r.width === 0 ||
        r.height === 0 ||
        el.closest(".visually-hidden, .nav-label, .brand-name")
      ) {
        continue;
      }
      const inContent = el.closest(".content") !== null;
      const limitRight = inContent ? content.right : vw;
      const limitLeft = inContent ? content.left : 0;
      if (r.right > limitRight + 1 || r.left < limitLeft - 1) {
        bad.push(`${el.tagName}.${el.className} [${Math.round(r.left)}..${Math.round(r.right)}]`);
      }
    }
    return bad.slice(0, 5);
  });
  expect(out, "elements outside the window or content area").toEqual([]);
}

const shot = (name: string) => ({ path: `e2e/screens/${name}.png` });

test("setup: all working, dark", async ({ page }) => {
  await open(page, { ok: ALL_GOOD });
  await expect(page.getByText("Signed in as octo-sample")).toBeVisible();
  await expectNoOverflow(page);
  const calls = await page.evaluate(() => (window as unknown as { __calls: string[] }).__calls);
  expect([...new Set(calls)].sort()).toEqual([
    "folders_list",
    "repos_discover",
    "repos_github",
    "repos_status",
    "tools_status",
  ]);
  await page.screenshot(shot("setup-dark"));
});

test("setup: all working, light", async ({ page }) => {
  await open(page, { ok: ALL_GOOD }, { theme: "light" });
  await expect(page.getByText("Signed in as octo-sample")).toBeVisible();
  await expectNoOverflow(page);
  await page.screenshot(shot("setup-light"));
});

test("repos: list with status", async ({ page }) => {
  await open(page, { ok: ALL_GOOD }, { screen: "repos" });
  await expect(page.getByRole("rowheader", { name: /^website/ })).toBeVisible();
  await expect(page.getByText("6 open PRs").first()).toBeVisible();
  await expect(page.getByText("Not on GitHub")).toBeVisible();
  await expect(page.getByText("No upstream", { exact: true })).toBeVisible();
  // The worktree belongs to design-system ("+2 worktrees"), and because its
  // upstream was deleted it keeps its own line under it: problems are never
  // folded away (review of PR #46).
  await expect(page.locator(".tag", { hasText: "+2 worktrees" })).toBeVisible();
  await expect(page.locator(".repo-sub")).toHaveCount(1);
  await expect(page.getByText("Upstream deleted")).toBeVisible();
  await expectNoOverflow(page);
  await page.screenshot(shot("repos-list"));
  await expect(page.getByText("2 conflicts")).toBeVisible();
  await expect(page.getByText("Can't read")).toBeVisible();
  await page.locator(".content").evaluate((el) => el.scrollTo(0, el.scrollHeight));
  await page.screenshot(shot("repos-list-bottom"));
});

test("repos: light", async ({ page }) => {
  await open(page, { ok: ALL_GOOD }, { screen: "repos", theme: "light" });
  await expect(page.getByRole("rowheader", { name: /^website/ })).toBeVisible();
  await expectNoOverflow(page);
  await page.screenshot(shot("repos-light"));
});

test("repos: no folders yet", async ({ page }) => {
  await open(
    page,
    { ok: ALL_GOOD },
    { screen: "repos", repos: { ...SAMPLE_REPOS, repos: [], folders: 0 } },
  );
  await expect(page.getByRole("button", { name: "Add a folder in Setup" })).toBeVisible();
  await expectNoOverflow(page);
  await page.screenshot(shot("repos-no-folders"));
});

test("repos: places that couldn't be read", async ({ page }) => {
  await open(
    page,
    { ok: ALL_GOOD },
    {
      screen: "repos",
      repos: {
        ...SAMPLE_REPOS,
        problems: [{ path: "E:\\Locked", detail: "Access is denied. (os error 5)" }],
        truncated: ["E:\\Huge"],
      },
    },
  );
  await page.getByText(/1 place couldn't be read/).click();
  await expect(page.getByText("Access is denied. (os error 5)")).toBeVisible();
  await expectNoOverflow(page);
  await page.screenshot(shot("repos-problems"));
});

test("repos: 200% text still fits", async ({ page }) => {
  await open(page, { ok: ALL_GOOD }, { screen: "repos", text: "200%" });
  await expect(page.getByRole("rowheader", { name: /^website/ })).toBeVisible();
  await expectNoOverflow(page);
  await page.screenshot(shot("repos-text-200"));
});

test("pulls: grouped with what blocks each, dark", async ({ page }) => {
  await open(page, { ok: ALL_GOOD }, { screen: "pulls" });
  await expect(page.getByText(/7 failing: lint, visual-tests/)).toBeVisible();
  await expect(page.getByText("Conflicts with main")).toBeVisible();
  await expect(page.getByText("GitHub is still checking")).toBeVisible();
  // The worktree's copy of the same GitHub repository isn't listed twice.
  await expect(page.getByText("Tokens for the new colour scale")).toHaveCount(1);
  // The offline repository with no earlier reading is listed, not hidden.
  await expect(page.getByText(/couldn't be read/)).toBeVisible();
  await expectNoOverflow(page);
  await page.screenshot(shot("pulls-dark"));
  await page.locator(".content").evaluate((el) => el.scrollTo(0, el.scrollHeight));
  await expect(page.getByText("Bump the build tooling")).toBeVisible();
  await page.screenshot(shot("pulls-dark-bottom"));
});

test("pulls: light", async ({ page }) => {
  await open(page, { ok: ALL_GOOD }, { screen: "pulls", theme: "light" });
  await expect(page.getByText(/7 failing: lint, visual-tests/)).toBeVisible();
  await expectNoOverflow(page);
  await page.screenshot(shot("pulls-light"));
});

test("pulls: Mine and search", async ({ page }) => {
  await open(page, { ok: ALL_GOOD }, { screen: "pulls" });
  await page.getByRole("button", { name: "Mine" }).click();
  await expect(page.getByText("Tokens for the new colour scale")).toHaveCount(0);
  await expect(page.getByText("Document spacing tokens")).toBeVisible();
  await page.getByRole("searchbox").fill("zzz");
  await expect(page.getByText("No pull requests match")).toBeVisible();
  await expectNoOverflow(page);
  await page.screenshot(shot("pulls-no-match"));
});

test("pulls: 200% text still fits", async ({ page }) => {
  await open(page, { ok: ALL_GOOD }, { screen: "pulls", text: "200%" });
  await expect(page.getByText(/7 failing: lint, visual-tests/)).toBeVisible();
  await expectNoOverflow(page);
  await page.screenshot(shot("pulls-text-200"));
});

test("pulls: nothing on GitHub", async ({ page }) => {
  await open(
    page,
    { ok: ALL_GOOD },
    {
      screen: "pulls",
      repos: {
        ...SAMPLE_REPOS,
        repos: SAMPLE_REPOS.repos.filter((r) => r.name === "mobile-app"),
      },
    },
  );
  await expect(page.getByText("None of your repositories are on GitHub")).toBeVisible();
  await expectNoOverflow(page);
  await page.screenshot(shot("pulls-none-on-github"));
});

test("sidebar: folds to an icon rail and remembers it", async ({ page }) => {
  await open(page, { ok: ALL_GOOD }, { screen: "repos" });
  await page.getByRole("button", { name: "Collapse sidebar" }).click();
  await expect(page.locator(".app")).toHaveAttribute("data-sidebar", "rail");
  await expectNoOverflow(page);
  await page.screenshot(shot("repos-sidebar-folded"));
  await page.reload();
  await expect(page.locator(".app")).toHaveAttribute("data-sidebar", "rail");
  await page.getByRole("button", { name: "Collapse sidebar" }).click();
  await expect(page.locator(".app")).toHaveAttribute("data-sidebar", "open");
});

test("keyboard: the Pull requests screen", async ({ page }) => {
  await open(page, { ok: ALL_GOOD }, { screen: "pulls" });
  await expect(page.getByText("Conflicts with main")).toBeVisible();
  const reached = await tabThrough(page, 25);
  for (const name of ["Pull requests", "Refresh", "Mine"]) expect(reached).toContain(name);
  expect(reached.some((n) => n === "INPUT" || n.includes("Search"))).toBe(true);
  expect(reached.some((n) => n.startsWith("About Blocked"))).toBe(true);
  expect(reached.some((n) => n.includes("(opens on GitHub)"))).toBe(true);
});

test("pulls: a title opens the pull request on GitHub", async ({ page }) => {
  await open(page, { ok: ALL_GOOD }, { screen: "pulls" });
  await page.getByRole("button", { name: /^Document spacing tokens/ }).click();
  const calls = () => page.evaluate(() => (window as unknown as { __calls: string[] }).__calls);
  await expect.poll(calls).toContain("pull_open");
});

test("branches: one line per branch, dark", async ({ page }) => {
  await open(page, { ok: ALL_GOOD }, { screen: "branches" });
  await expect(page.getByText("Merged (PR #44)")).toBeVisible();
  await expect(page.getByText("design-system-icons (missing)")).toBeVisible();
  await expectNoOverflow(page);
  await page.screenshot(shot("branches-dark"));
});

test("branches: light", async ({ page }) => {
  await open(page, { ok: ALL_GOOD }, { screen: "branches", theme: "light" });
  await expect(page.getByText("Merged (PR #44)")).toBeVisible();
  await expectNoOverflow(page);
  await page.screenshot(shot("branches-light"));
});

test("branches: 200% text still fits", async ({ page }) => {
  await open(page, { ok: ALL_GOOD }, { screen: "branches", text: "200%" });
  await expect(page.getByText("Merged (PR #44)")).toBeVisible();
  await expectNoOverflow(page);
  await page.screenshot(shot("branches-text-200"));
});

test("branches: Fetch", async ({ page }) => {
  await open(page, { ok: ALL_GOOD }, { screen: "branches" });
  await expect(page.getByText("Merged (PR #44)")).toBeVisible();
  await page.getByRole("button", { name: "Fetch", exact: true }).click();
  const calls = () => page.evaluate(() => (window as unknown as { __calls: string[] }).__calls);
  await expect.poll(calls).toContain("repo_fetch");
});

test("keyboard: the Branches screen", async ({ page }) => {
  await open(page, { ok: ALL_GOOD }, { screen: "branches" });
  await expect(page.getByText("Merged (PR #44)")).toBeVisible();
  const reached = await tabThrough(page, 30);
  for (const name of [
    "Fetch",
    "Refresh",
    "All",
    "Not merged",
    "In a worktree",
    "Branch",
    "Updated",
  ]) {
    expect(reached).toContain(name);
  }
  expect(reached.some((n) => n === "Search branches")).toBe(true);
});

test("graph: dark", async ({ page }) => {
  await open(page, { ok: ALL_GOOD }, { screen: "graph" });
  await expect(page.getByText("Merge feature/date-picker into develop")).toBeVisible();
  await expect(page.getByText("origin/spike/icons")).toBeVisible();
  await expectNoOverflow(page);
  await page.screenshot(shot("graph-dark"));
});

test("graph: light", async ({ page }) => {
  await open(page, { ok: ALL_GOOD }, { screen: "graph", theme: "light" });
  await expect(page.getByText("Merge feature/date-picker into develop")).toBeVisible();
  await expectNoOverflow(page);
  await page.screenshot(shot("graph-light"));
});

test("graph: 200% text still fits", async ({ page }) => {
  await open(page, { ok: ALL_GOOD }, { screen: "graph", text: "200%" });
  await expect(page.getByText("Merge feature/date-picker into develop")).toBeVisible();
  await expectNoOverflow(page);
  await page.screenshot(shot("graph-text-200"));
});

test("keyboard: the Graph screen", async ({ page }) => {
  await open(page, { ok: ALL_GOOD }, { screen: "graph" });
  await expect(page.getByText("Merge feature/date-picker into develop")).toBeVisible();
  const reached = await tabThrough(page, 25);
  for (const name of ["Graph", "Refresh"]) expect(reached).toContain(name);
});

test("keyboard: graph rows are one tab stop and show the full subject", async ({ page }) => {
  await open(page, { ok: ALL_GOOD }, { screen: "graph" });
  await expect(page.getByText("Merge feature/date-picker into develop")).toBeVisible();
  const first = page.locator(".graph-table tbody tr").first();
  await first.focus();
  await page.keyboard.press("ArrowDown");
  await page.keyboard.press("ArrowDown");
  const third = page.locator(".graph-table tbody tr").nth(2);
  await expect(third).toBeFocused();
  await expect(page.getByRole("tooltip")).toBeVisible();
  // Tab leaves the table in one press.
  await page.keyboard.press("Tab");
  expect(await page.evaluate(() => !!document.activeElement?.closest(".graph-table tbody"))).toBe(
    false,
  );
  await page.keyboard.press("Shift+Tab");
  await expect(third).toBeFocused();
  await expect(page.locator(".page-meta")).toContainText("GitHub as of");
  await expectNoOverflow(page);
  // The picture: the second commit focused, with the header in view.
  await page.keyboard.press("Home");
  await page.keyboard.press("ArrowDown");
  await page.evaluate(() => window.scrollTo(0, 0));
  await expect(page.getByRole("tooltip")).toBeVisible();
  await page.waitForTimeout(400);
  await page.screenshot(shot("graph-keyboard"));
});

test("folders: empty state", async ({ page }) => {
  await open(page, { ok: ALL_GOOD }, { folders: [] });
  await expect(page.getByText("No folders yet")).toBeVisible();
  await expect(page.getByRole("button", { name: "Add folder" })).toHaveCount(1);
  await expectNoOverflow(page);
  await page.getByText("No folders yet").scrollIntoViewIfNeeded();
  await page.screenshot(shot("folders-empty"));
});

test("folders: list with a missing folder", async ({ page }) => {
  await open(page, { ok: ALL_GOOD });
  await expect(page.getByText("Missing")).toBeVisible();
  await expect(page.locator(".status-chip", { hasText: "Can't reach" })).toBeVisible();
  await expectNoOverflow(page);
  await page.locator(".folders-card").scrollIntoViewIfNeeded();
  await page.screenshot(shot("folders-list"));
});

test("folders: 200% text still fits", async ({ page }) => {
  await open(page, { ok: ALL_GOOD }, { text: "200%" });
  await expect(page.getByText("Missing")).toBeVisible();
  await expectNoOverflow(page);
  await page.locator(".folders-card").scrollIntoViewIfNeeded();
  await page.screenshot(shot("folders-text-200"));
});

test("setup: problems with actions", async ({ page }) => {
  await open(page, { ok: PROBLEMS });
  await expect(page.getByText("The GitHub CLI isn't installed")).toBeVisible();
  await expect(page.getByText("Unknown")).toBeVisible();
  await expectNoOverflow(page);
  await page.screenshot(shot("setup-problems-dark"));
});

test("setup: 200% text still fits", async ({ page }) => {
  await open(page, { ok: PROBLEMS }, { text: "200%" });
  await expect(page.getByText("The GitHub CLI isn't installed")).toBeVisible();
  await expectNoOverflow(page);
  await page.screenshot(shot("setup-text-200"));
});

test("setup: loading", async ({ page }) => {
  await open(page, "never");
  await expect(page.locator(".tools-card .loading-rows")).toBeVisible();
  await page.screenshot(shot("setup-loading"));
});

test("setup: error", async ({ page }) => {
  await open(page, {
    err: "The tools check stopped unexpectedly (task cancelled). Press Check again.",
  });
  await expect(page.getByRole("alert")).toBeVisible();
  await expectNoOverflow(page);
  await page.screenshot(shot("setup-error"));
});

test("keyboard: tab reaches every control with a visible focus ring", async ({ page }) => {
  await open(page, { ok: ALL_GOOD });
  await expect(page.getByText("Git 2.51.1")).toBeVisible();
  const reached: string[] = [];
  for (let i = 0; i < 30; i++) {
    await page.keyboard.press("Tab");
    const info = await page.evaluate(() => {
      const el = document.activeElement as HTMLElement | null;
      if (!el || el === document.body) return null;
      const style = getComputedStyle(el);
      return {
        name: el.getAttribute("aria-label") ?? el.textContent?.trim() ?? el.tagName,
        ring: style.outlineStyle !== "none" && style.outlineWidth !== "0px",
      };
    });
    if (info) {
      expect(info.ring, `focus ring on ${info.name}`).toBe(true);
      reached.push(info.name);
    }
  }
  for (const name of ["Setup", "Check again", "Dark", "Light"]) {
    expect(reached).toContain(name);
  }
});

test("theme: a saved light theme is applied before the app paints", async ({ page }) => {
  // Hold the app bundle back: only the head script can have set the theme.
  await page.route("**/assets/*.js", async (route) => {
    await new Promise((r) => setTimeout(r, 800));
    await route.continue();
  });
  await page.addInitScript(() => localStorage.setItem("overlook.theme", "light"));
  await page.goto("/", { waitUntil: "commit" });
  await page.waitForFunction(() => document.documentElement.dataset.theme !== undefined);
  expect(await page.evaluate(() => document.documentElement.dataset.theme)).toBe("light");
  expect(await page.locator(".app").count()).toBe(0);
});

test("theme: choosing a theme sticks after a restart", async ({ page }) => {
  await open(page, { ok: ALL_GOOD });
  await page.getByRole("button", { name: "Light" }).click();
  await expect(page.getByRole("button", { name: "Light" })).toHaveAttribute("aria-pressed", "true");
  await page.reload();
  expect(await page.evaluate(() => document.documentElement.dataset.theme)).toBe("light");
});

test("keyboard: F5 re-checks instead of reloading", async ({ page }) => {
  await open(page, { ok: ALL_GOOD });
  await expect(page.getByText("Git 2.51.1")).toBeVisible();
  await page.evaluate(() => ((window as unknown as { __marker: number }).__marker = 1));
  await page.keyboard.press("F5");
  const toolCalls = () =>
    page.evaluate(
      () =>
        (window as unknown as { __calls: string[] }).__calls.filter((c) => c === "tools_status")
          .length,
    );
  await expect.poll(toolCalls).toBe(2);
  // Same page: a reload would have dropped the marker.
  expect(await page.evaluate(() => (window as unknown as { __marker?: number }).__marker)).toBe(1);
});

/** Tabs through the page and returns what got focus, checking each has a
 * visible focus ring. */
async function tabThrough(page: Page, presses: number) {
  const reached: string[] = [];
  for (let i = 0; i < presses; i++) {
    await page.keyboard.press("Tab");
    const info = await page.evaluate(() => {
      const el = document.activeElement as HTMLElement | null;
      if (!el || el === document.body) return null;
      const style = getComputedStyle(el);
      return {
        name: el.getAttribute("aria-label") ?? el.textContent?.trim() ?? el.tagName,
        ring: style.outlineStyle !== "none" && style.outlineWidth !== "0px",
      };
    });
    if (info) {
      expect(info.ring, `focus ring on ${info.name}`).toBe(true);
      reached.push(info.name);
    }
  }
  return reached;
}

test("keyboard: the Repositories screen", async ({ page }) => {
  await open(
    page,
    { ok: ALL_GOOD },
    {
      screen: "repos",
      repos: {
        ...SAMPLE_REPOS,
        problems: [{ path: "E:\\Locked", detail: "Access is denied. (os error 5)" }],
      },
    },
  );
  await expect(page.getByRole("rowheader", { name: /^website/ })).toBeVisible();
  const reached = await tabThrough(page, 25);
  for (const name of ["Repositories", "Setup", "Scan again"]) expect(reached).toContain(name);
  expect(reached.some((n) => n.includes("couldn't be read"))).toBe(true);
});

test("keyboard: the Folders card", async ({ page }) => {
  await open(page, { ok: ALL_GOOD });
  await expect(page.getByText("Missing")).toBeVisible();
  const reached = await tabThrough(page, 30);
  expect(reached).toContain("Add folder");
  expect(reached.some((n) => n.startsWith("Remove "))).toBe(true);
});
