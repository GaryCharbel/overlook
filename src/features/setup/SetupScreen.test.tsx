// @vitest-environment jsdom
import { QueryClient } from "@tanstack/react-query";
import { cleanup, fireEvent, render, screen, waitFor, within } from "@testing-library/react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import App from "../../App";
import type { ToolsReport } from "../../api/tools";

// tools_status answers come from `invoke`; the folder commands from `folders`.
const invoke = vi.fn();
const folders = vi.fn();
const repos = vi.fn();
const statuses = vi.fn();
const githubFn = vi.fn();
const branchesFn = vi.fn();
const graphFn = vi.fn();
const fetchFn = vi.fn();
vi.mock("@tauri-apps/api/core", () => ({
  invoke: (cmd: string, args?: unknown) =>
    cmd.startsWith("folders_")
      ? folders(cmd, args)
      : cmd === "repos_discover"
        ? repos(cmd, args)
        : cmd === "repos_status"
          ? statuses(cmd, args)
          : cmd === "repos_github"
            ? githubFn(cmd, args)
            : cmd === "repo_branches"
              ? branchesFn(cmd, args)
              : cmd === "repo_graph"
                ? graphFn(cmd, args)
                : cmd === "repo_fetch"
                  ? fetchFn(cmd, args)
                  : invoke(cmd, args),
}));

function renderApp(initialRoute: "setup" | "repos" | "pulls" | "branches" | "graph" = "setup") {
  const client = new QueryClient({ defaultOptions: { queries: { retry: false } } });
  return render(<App client={client} initialRoute={initialRoute} />);
}

// jsdom has no ResizeObserver; Radix tooltips use it when a trigger gets focus.
globalThis.ResizeObserver ??= class {
  observe() {}
  unobserve() {}
  disconnect() {}
};

beforeEach(() => {
  Object.defineProperty(window, "__TAURI_INTERNALS__", { value: {}, configurable: true });
  window.matchMedia = vi.fn().mockReturnValue({
    matches: false,
    addEventListener: vi.fn(),
    removeEventListener: vi.fn(),
  });
  invoke.mockReset();
  folders.mockReset();
  folders.mockResolvedValue([]);
  githubFn.mockReset();
  branchesFn.mockReset();
  graphFn.mockReset();
  fetchFn.mockReset();
  githubFn.mockResolvedValue({ repos: [], fetchedAt: 1 });
  statuses.mockReset();
  statuses.mockResolvedValue({ repos: [], checkedAt: 1 });
  repos.mockReset();
  repos.mockResolvedValue({ repos: [], problems: [], truncated: [], folders: 0, scannedAt: 1 });
  localStorage.clear();
  delete document.documentElement.dataset.theme;
});
afterEach(cleanup);

const allGood: ToolsReport = {
  git: { state: "ok", label: "Git 2.51.1" },
  gh: { state: "ok", label: "GitHub CLI 2.92.0" },
  signIn: { state: "ok", label: "Signed in as octo-sample" },
  login: "octo-sample",
  checkedAt: 1_700_000_000,
};

describe("Setup screen", () => {
  it("shows each tool with its state as a word, not colour alone", async () => {
    invoke.mockResolvedValue(allGood);
    renderApp();
    expect(await screen.findByText("Git 2.51.1")).toBeTruthy();
    expect(screen.getByText("Signed in as octo-sample")).toBeTruthy();
    expect(screen.getAllByText("Working")).toHaveLength(3);
    expect(invoke).toHaveBeenCalledWith("tools_status", undefined);
  });

  it("shows unknown as unknown, with what to do", async () => {
    invoke.mockResolvedValue({
      ...allGood,
      signIn: {
        state: "unknown",
        title: "Couldn't reach GitHub to confirm your sign-in",
        action: "Check your connection, then press Check again.",
      },
    } satisfies ToolsReport);
    renderApp();
    expect(await screen.findByText("Couldn't reach GitHub to confirm your sign-in")).toBeTruthy();
    expect(screen.getByText("Unknown")).toBeTruthy();
    expect(screen.getAllByText("Working")).toHaveLength(2);
  });

  it("renders backticked commands in actions as code", async () => {
    invoke.mockResolvedValue({
      ...allGood,
      signIn: {
        state: "warning",
        title: "The GitHub CLI isn't signed in to github.com",
        action: "Run `gh auth login` in a terminal, then press Check again.",
      },
    } satisfies ToolsReport);
    renderApp();
    const code = await screen.findByText("gh auth login");
    expect(code.tagName).toBe("CODE");
    expect(screen.getByText("Needs attention")).toBeTruthy();
  });

  it("turns a failed call into an actionable error with a retry", async () => {
    invoke.mockRejectedValueOnce("The tools check stopped unexpectedly");
    invoke.mockResolvedValueOnce(allGood);
    renderApp();
    expect(await screen.findByRole("alert")).toBeTruthy();
    expect(screen.getByText("The tools check stopped unexpectedly")).toBeTruthy();
    within(screen.getByRole("alert")).getByRole("button", { name: "Check again" }).click();
    await waitFor(() => expect(screen.getByText("Git 2.51.1")).toBeTruthy());
    // The retry button is gone, so focus moves to the card heading.
    await waitFor(() => expect(document.activeElement?.textContent).toBe("Tools"));
  });

  it("explains what to do when opened outside the app", async () => {
    // @ts-expect-error test removes the Tauri bridge
    delete window.__TAURI_INTERNALS__;
    renderApp();
    // Both cards say so, each with the command to run.
    await waitFor(() =>
      expect(screen.getAllByText("Overlook's core isn't running in this window")).toHaveLength(2),
    );
    for (const el of screen.getAllByText("npm run tauri dev")) expect(el.tagName).toBe("CODE");
  });
});

describe("Shell", () => {
  it("applies and remembers the chosen theme", async () => {
    invoke.mockResolvedValue(allGood);
    renderApp();
    expect(document.documentElement.dataset.theme).toBe("dark");
    fireEvent.click(screen.getByRole("button", { name: "Light" }));
    expect(document.documentElement.dataset.theme).toBe("light");
    expect(localStorage.getItem("overlook.theme")).toBe("light");
    expect(screen.getByRole("button", { name: "Light" }).getAttribute("aria-pressed")).toBe("true");
  });

  it("does not swallow Ctrl+digit typed in a text field", () => {
    invoke.mockResolvedValue(allGood);
    renderApp();
    const input = document.createElement("input");
    document.body.appendChild(input);
    const e = new KeyboardEvent("keydown", {
      key: "1",
      ctrlKey: true,
      bubbles: true,
      cancelable: true,
    });
    input.dispatchEvent(e);
    expect(e.defaultPrevented).toBe(false);
    input.remove();
  });
});

describe("Folders card", () => {
  beforeEach(() => invoke.mockResolvedValue(allGood));

  it("shows an empty state with one Add folder button", async () => {
    renderApp();
    expect(await screen.findByText("No folders yet")).toBeTruthy();
    expect(screen.getAllByRole("button", { name: "Add folder" })).toHaveLength(1);
  });

  it("lists folders and explains a missing one", async () => {
    folders.mockResolvedValue([
      { path: "C:\\Users\\Sample\\Desktop", state: "ok" },
      { path: "E:\\Projects", state: "missing" },
    ]);
    renderApp();
    expect(await screen.findByText("C:\\Users\\Sample\\Desktop")).toBeTruthy();
    expect(screen.getByText("Missing")).toBeTruthy();
    expect(screen.getByText(/Reconnect the drive/)).toBeTruthy();
    expect(screen.getByRole("button", { name: "Remove E:\\Projects" })).toBeTruthy();
  });

  it("adds a folder and says so", async () => {
    folders.mockImplementation(async (cmd: string) =>
      cmd === "folders_add"
        ? { folders: [{ path: "D:\\code", state: "ok" }], added: "D:\\code", replaced: [] }
        : [],
    );
    renderApp();
    fireEvent.click(await screen.findByRole("button", { name: "Add folder" }));
    expect(await screen.findByText("D:\\code", { selector: ".folder-path" })).toBeTruthy();
    expect(screen.getAllByText("Added D:\\code.").length).toBeGreaterThan(0);
    // The empty-state button is gone; focus moves to the Add button in the heading.
    await waitFor(() => expect(document.activeElement?.textContent).toBe("Add folder"));
  });

  it("says nothing when the picker is cancelled", async () => {
    folders.mockImplementation(async (cmd: string) =>
      cmd === "folders_add" ? { folders: [], added: null, replaced: [] } : [],
    );
    renderApp();
    fireEvent.click(await screen.findByRole("button", { name: "Add folder" }));
    await waitFor(() => expect(folders).toHaveBeenCalledWith("folders_add", undefined));
    expect(screen.queryByText(/^Added/)).toBeNull();
    expect(screen.queryByRole("alert")).toBeNull();
  });

  it("shows the core's title and action when adding fails", async () => {
    folders.mockImplementation(async (cmd: string) => {
      if (cmd === "folders_add") {
        throw {
          title: "This folder is inside C:\\Users\\Sample, which is already in the list",
          action: "Nothing to do: its repositories are found through the parent folder.",
        };
      }
      return [{ path: "C:\\Users\\Sample", state: "ok" }];
    });
    renderApp();
    fireEvent.click(await screen.findByRole("button", { name: "Add folder" }));
    const alert = await screen.findByRole("alert");
    expect(within(alert).getByText(/already in the list/)).toBeTruthy();
    expect(within(alert).getByText(/parent folder/)).toBeTruthy();
  });

  it("removes a folder", async () => {
    folders.mockImplementation(async (cmd: string) =>
      cmd === "folders_remove" ? [] : [{ path: "D:\\code", state: "ok" }],
    );
    renderApp();
    fireEvent.click(await screen.findByRole("button", { name: "Remove D:\\code" }));
    expect(await screen.findByText("No folders yet")).toBeTruthy();
    expect(folders).toHaveBeenCalledWith("folders_remove", { path: "D:\\code" });
    expect(screen.getAllByText("Overlook no longer looks in D:\\code").length).toBeGreaterThan(0);
  });

  it("moves focus to the next folder's remove button after a remove", async () => {
    let list = [
      { path: "C:\\Users\\Sample\\a", state: "ok" },
      { path: "C:\\Users\\Sample\\b", state: "ok" },
    ];
    folders.mockImplementation(async (cmd: string, args?: { path: string }) => {
      if (cmd === "folders_remove") list = list.filter((f) => f.path !== args?.path);
      return list;
    });
    renderApp();
    fireEvent.click(await screen.findByRole("button", { name: "Remove C:\\Users\\Sample\\a" }));
    await waitFor(() =>
      expect(document.activeElement?.getAttribute("aria-label")).toBe(
        "Remove C:\\Users\\Sample\\b",
      ),
    );
  });

  it("says a folder it can't reach is unreachable, not missing", async () => {
    folders.mockResolvedValue([{ path: "\\\\nas\\repos", state: "unreachable" }]);
    renderApp();
    expect(await screen.findByText("Can't reach")).toBeTruthy();
    expect(screen.queryByText("Missing")).toBeNull();
    expect(screen.getByText(/press F5/)).toBeTruthy();
  });

  it("says which folders a new parent replaced", async () => {
    folders.mockImplementation(async (cmd: string) =>
      cmd === "folders_add"
        ? {
            folders: [{ path: "C:\\Users\\Sample", state: "ok" }],
            added: "C:\\Users\\Sample",
            replaced: ["C:\\Users\\Sample\\a", "C:\\Users\\Sample\\b"],
          }
        : [],
    );
    renderApp();
    fireEvent.click(await screen.findByRole("button", { name: "Add folder" }));
    expect(
      (await screen.findAllByText("Added C:\\Users\\Sample. It replaces 2 folders inside it."))
        .length,
    ).toBeGreaterThan(0);
  });

  it("shows what to do when the folder list can't be read", async () => {
    folders.mockRejectedValue({
      title: "Overlook couldn't read its settings file (expected value at line 1)",
      action:
        "It only holds your folder list. Delete settings.json and press Try again to start over.",
    });
    renderApp();
    expect(await screen.findByText(/couldn't read its settings file/)).toBeTruthy();
    expect(screen.getByRole("button", { name: "Try again" })).toBeTruthy();
  });

  it("moves focus to Add folder after removing the last folder", async () => {
    let list = [{ path: "D:\\code", state: "ok" }];
    folders.mockImplementation(async (cmd: string) => {
      if (cmd === "folders_remove") list = [];
      return list;
    });
    renderApp();
    fireEvent.click(await screen.findByRole("button", { name: "Remove D:\\code" }));
    expect(await screen.findByText("No folders yet")).toBeTruthy();
    await waitFor(() => expect(document.activeElement?.textContent).toBe("Add folder"));
  });
});

describe("Repositories screen", () => {
  const sample = (over = {}) => ({
    repos: [
      { path: "C:\\Sample\\app", name: "app", kind: "main", folder: "C:\\Sample" },
      {
        path: "C:\\Sample\\app-feature",
        name: "app-feature",
        kind: "worktree",
        folder: "C:\\Sample",
      },
    ],
    problems: [],
    truncated: [],
    folders: 1,
    scannedAt: 1767000000,
    ...over,
  });

  it("is the first screen and lists what was found", async () => {
    repos.mockResolvedValue(sample());
    render(<App client={new QueryClient({ defaultOptions: { queries: { retry: false } } })} />);
    expect(await screen.findByRole("heading", { name: "Repositories", level: 1 })).toBeTruthy();
    expect(await screen.findByRole("rowheader", { name: /^app:/ })).toBeTruthy();
    expect(screen.getByText("Worktree")).toBeTruthy();
    expect(screen.getByText("2")).toBeTruthy();
    expect(screen.getByText(/in 1 folder/)).toBeTruthy();
  });

  it("shows the path when two repositories share a folder name", async () => {
    repos.mockResolvedValue(
      sample({
        repos: [
          { path: "C:\\Sample\\app", name: "app", kind: "main", folder: "C:\\Sample" },
          { path: "D:\\Work\\app", name: "app", kind: "main", folder: "D:\\Work" },
          { path: "C:\\Sample\\site", name: "site", kind: "main", folder: "C:\\Sample" },
        ],
      }),
    );
    renderApp("repos");
    expect(await screen.findByText("D:\\Work\\app")).toBeTruthy();
    expect(screen.getAllByText("C:\\Sample\\app").length).toBeGreaterThan(0);
    // A unique name keeps its path in the tooltip only.
    expect(document.querySelectorAll(".repo-path")).toHaveLength(2);
  });

  it("with no folders, leads to Setup", async () => {
    renderApp("repos");
    fireEvent.click(await screen.findByRole("button", { name: "Add a folder in Setup" }));
    const title = await screen.findByRole("heading", { name: "Setup", level: 1 });
    // The button that was pressed is gone: focus lands on the new title.
    await waitFor(() => expect(document.activeElement).toBe(title));
  });

  it("says when nothing was found in the folders", async () => {
    repos.mockResolvedValue(sample({ repos: [] }));
    renderApp("repos");
    expect(await screen.findByText("No repositories found in your folders")).toBeTruthy();
  });

  it("shows places it couldn't read instead of hiding them", async () => {
    repos.mockResolvedValue(
      sample({
        problems: [{ path: "E:\\Locked", detail: "Access is denied. (os error 5)" }],
        truncated: ["E:\\Huge"],
      }),
    );
    renderApp("repos");
    expect(await screen.findByText(/1 place couldn't be read/)).toBeTruthy();
    expect(screen.getByText(/scan stopped early there/)).toBeTruthy();
    expect(screen.getByText("E:\\Huge")).toBeTruthy();
  });

  it("shows the core's error with a retry", async () => {
    repos.mockRejectedValue({
      title: "Overlook couldn't open its settings file (Access is denied.)",
      action: "Check that the file isn't open in another program or blocked, then press Try again.",
    });
    renderApp("repos");
    expect(await screen.findByText(/couldn't open its settings file/)).toBeTruthy();
    expect(screen.getByRole("button", { name: "Try again" })).toBeTruthy();
  });

  describe("folded worktrees", () => {
    const foldedSample = () =>
      sample({
        repos: [
          {
            path: "C:\\Sample\\app",
            name: "app",
            kind: "main",
            folder: "C:\\Sample",
            worktrees: 1,
          },
          {
            path: "C:\\Sample\\app-feature",
            name: "app-feature",
            kind: "worktree",
            folder: "C:\\Sample",
            main: "C:\\Sample\\app",
          },
        ],
      });

    it("issue #50: when the status read fails, the worktree tip says unreadable, not pending", async () => {
      repos.mockResolvedValue(foldedSample());
      statuses.mockRejectedValue({
        title: "Reading the status stopped unexpectedly",
        action: "Press Scan again.",
      });
      renderApp("repos");
      const tag = await screen.findByText("+1 worktree");
      await waitFor(() =>
        expect(tag.parentElement?.nextElementSibling?.textContent).toBe(
          ": Couldn't be read: app-feature.",
        ),
      );
      expect(screen.queryByText(/Not read yet/)).toBeNull();
    });

    it("issue #52: the worktree names are reachable by keyboard and read once", async () => {
      repos.mockResolvedValue(foldedSample());
      statuses.mockResolvedValue({
        repos: [
          {
            path: "C:\\Sample\\app-feature",
            reading: {
              state: "ok",
              status: {
                head: { kind: "branch", name: "feature", oid: "b".repeat(40) },
                upstream: { name: "origin/feature", ahead: 0, behind: 0, gone: false },
                changedEntries: 0,
                staged: 0,
                unstaged: 0,
                untrackedItems: 0,
                conflicted: 0,
                stashes: 0,
                reliable: true,
              },
            },
          },
        ],
        checkedAt: 1767000000,
      });
      renderApp("repos");
      const trigger = (await screen.findByText("+1 worktree")).parentElement as HTMLElement;
      expect(trigger.tabIndex).toBe(0);
      // Reading mode gets the names next to the tag, not inside it.
      expect(trigger.textContent).toBe("+1 worktree");
      await waitFor(() =>
        expect(trigger.nextElementSibling?.textContent).toBe(
          ": Nothing to look at in: app-feature.",
        ),
      );
      // Focus opens the tooltip with the names.
      trigger.focus();
      expect((await screen.findByRole("tooltip")).textContent).toBe(
        "Nothing to look at in: app-feature.",
      );
    });

    it("issue #51: GitHub is read once for a repository and its folded worktree, on both screens", async () => {
      repos.mockResolvedValue(foldedSample());
      renderApp("repos");
      await waitFor(() =>
        expect(githubFn).toHaveBeenCalledWith("repos_github", { paths: ["C:\\Sample\\app"] }),
      );
      fireEvent.click(screen.getByRole("button", { name: "Pull requests" }));
      await screen.findByRole("heading", { name: "Pull requests", level: 1 });
      // Same list, so Pull requests reuses the reading instead of starting another.
      expect(githubFn).toHaveBeenCalledTimes(1);
    });
  });

  it("scans again after a folder is removed", async () => {
    repos.mockResolvedValue(sample());
    folders.mockImplementation(async (cmd: string) =>
      cmd === "folders_remove" ? [] : [{ path: "C:\\Sample", state: "ok" }],
    );
    renderApp("repos");
    expect(await screen.findByRole("rowheader", { name: /^app:/ })).toBeTruthy();
    expect(repos).toHaveBeenCalledTimes(1);
    fireEvent.click(screen.getByRole("button", { name: "Setup" }));
    fireEvent.click(await screen.findByRole("button", { name: "Remove C:\\Sample" }));
    await screen.findByText("No folders yet");
    // Back on Repositories, the stale list is scanned again (not served from cache).
    fireEvent.click(screen.getByRole("button", { name: "Repositories" }));
    await waitFor(() => expect(repos).toHaveBeenCalledTimes(2));
  });
});

describe("Repository status on the cards", () => {
  const one = (path: string) => ({
    repos: [{ path, name: "app", kind: "main", folder: "C:\\Sample" }],
    problems: [],
    truncated: [],
    folders: 1,
    scannedAt: 1767000000,
  });
  const base = {
    head: { kind: "branch", name: "main", oid: "a".repeat(40) },
    upstream: { name: "origin/main", ahead: 0, behind: 0, gone: false },
    changedEntries: 0,
    staged: 0,
    unstaged: 0,
    untrackedItems: 0,
    conflicted: 0,
    stashes: 0,
    reliable: true,
  };
  const withStatus = async (status: object) => {
    repos.mockResolvedValue(one("C:\\Sample\\app"));
    statuses.mockResolvedValue({
      repos: [
        { path: "C:\\Sample\\app", reading: { state: "ok", status: { ...base, ...status } } },
      ],
      checkedAt: 1767000000,
    });
    renderApp("repos");
    await screen.findByText(/^Status /);
  };

  it("asks for the status of the repositories it found", async () => {
    await withStatus({});
    expect(statuses).toHaveBeenCalledWith("repos_status", { paths: ["C:\\Sample\\app"] });
    expect(screen.getByText("Clean")).toBeTruthy();
    expect(screen.getByText("In sync")).toBeTruthy();
  });

  it("shows changes, conflicts, stashes and ahead/behind in words", async () => {
    await withStatus({
      changedEntries: 2,
      staged: 1,
      unstaged: 2,
      untrackedItems: 3,
      conflicted: 1,
      stashes: 2,
      upstream: { name: "origin/main", ahead: 2, behind: 1, gone: false },
    });
    // 2 changed files (one staged and edited again) + 3 untracked = 5, not 6.
    expect(screen.getByText("5 changes")).toBeTruthy();
    expect(screen.getByText("1 conflict")).toBeTruthy();
    expect(screen.getByText("2 stashes")).toBeTruthy();
    expect(
      screen.getByText(
        ": 2 commits not on origin/main yet; 1 commit on origin/main not here yet (as of the last fetch)",
      ),
    ).toBeTruthy();
  });

  it("says when a branch has no upstream, or its upstream was deleted", async () => {
    await withStatus({ upstream: null });
    expect(screen.getByText("No upstream")).toBeTruthy();
    cleanup();
    await withStatus({ upstream: { name: "origin/old", ahead: null, behind: null, gone: true } });
    expect(screen.getByText("Upstream deleted")).toBeTruthy();
  });

  it("shows detached and unborn heads plainly", async () => {
    await withStatus({ head: { kind: "detached", oid: "abc1234def" }, upstream: null });
    expect(await screen.findByText("Detached at abc1234")).toBeTruthy();
    expect(screen.queryByText("No upstream")).toBeNull();
  });

  it("marks a partly unread status instead of trusting it", async () => {
    await withStatus({ reliable: false });
    expect(screen.getByText("Partly unread")).toBeTruthy();
  });

  it("explains a repository it can't read", async () => {
    repos.mockResolvedValue(one("C:\\Sample\\app"));
    statuses.mockResolvedValue({
      repos: [
        {
          path: "C:\\Sample\\app",
          reading: {
            state: "failed",
            title: "This folder isn't a Git repository any more",
            action: "It may have been moved or deleted. Press Scan again to update the list.",
          },
        },
      ],
      checkedAt: 1,
    });
    renderApp("repos");
    expect(await screen.findByText("Can't read")).toBeTruthy();
    expect(screen.getByText(/isn't a Git repository any more/)).toBeTruthy();
  });

  it("a repository with only conflicts isn't called clean", async () => {
    await withStatus({ conflicted: 2 });
    expect(screen.getByText("2 conflicts")).toBeTruthy();
    expect(screen.queryByText("Clean")).toBeNull();
  });

  it("says when a refresh failed instead of showing the old reading as current", async () => {
    await withStatus({});
    statuses.mockRejectedValue({
      title: "Overlook couldn't open its settings file (Access is denied.)",
      action: "Check that the file isn't open in another program, then press Try again.",
    });
    fireEvent.click(screen.getByRole("button", { name: "Scan again" }));
    expect(await screen.findByText(/Couldn't refresh the status/)).toBeTruthy();
    expect(screen.getByText(/isn't open in another program/)).toBeTruthy();
    expect(screen.getByText("Clean")).toBeTruthy();
  });
});

describe("GitHub on the cards", () => {
  const one = {
    repos: [{ path: "C:\\Sample\\app", name: "app", kind: "main", folder: "C:\\Sample" }],
    problems: [],
    truncated: [],
    folders: 1,
    scannedAt: 1767000000,
  };
  const show = async (github: object) => {
    repos.mockResolvedValue(one);
    githubFn.mockResolvedValue({
      repos: [{ path: "C:\\Sample\\app", github }],
      fetchedAt: 1767000000,
    });
    renderApp("repos");
    await screen.findByText(/^Status /);
    // Wait until the GitHub line has loaded (no placeholder left).
    await waitFor(() => {
      expect(document.querySelector(".repo-github")).not.toBeNull();
      expect(document.querySelector(".repo-github .skeleton")).toBeNull();
    });
  };

  it("shows open pull requests and failing or running checks", async () => {
    await show({
      state: "ok",
      repo: { owner: "octo-org", name: "app" },
      prs: { open: 3, drafts: 1, failing: 1, running: 1 },
    });
    expect(githubFn).toHaveBeenCalledWith("repos_github", { paths: ["C:\\Sample\\app"] });
    expect(screen.getByText("3 open PRs")).toBeTruthy();
    expect(screen.getByText("1 PR failing")).toBeTruthy();
    expect(screen.getByText("1 PR running")).toBeTruthy();
  });

  it("says when there's nothing open, or the repo isn't on GitHub", async () => {
    await show({
      state: "ok",
      repo: { owner: "octo-org", name: "app" },
      prs: { open: 0, drafts: 0, failing: 0, running: 0 },
    });
    expect(screen.getByText("No open PRs")).toBeTruthy();
    cleanup();
    await show({ state: "notGithub" });
    expect(screen.getByText("Not on GitHub")).toBeTruthy();
  });

  it("offline is unknown, never zero", async () => {
    await show({
      state: "failed",
      title: "Couldn't reach GitHub",
      action:
        "Check your connection; Overlook tries again in a few minutes, or press F5 to refresh.",
      offline: true,
    });
    expect(screen.getByText("GitHub unreachable")).toBeTruthy();
    expect(screen.queryByText("No open PRs")).toBeNull();
    // Every read failed: the header says so instead of a fresh-looking time.
    expect(screen.getByText(/· GitHub unreachable/)).toBeTruthy();
    expect(screen.queryByText(/· GitHub (?!unreachable)/)).toBeNull();
  });

  it("a failed refresh keeps the old data and says how old it is", async () => {
    await show({
      state: "ok",
      repo: { owner: "octo-org", name: "app" },
      prs: { open: 2, drafts: 0, failing: 0, running: 0 },
    });
    githubFn.mockRejectedValue({
      title: "Reading GitHub stopped unexpectedly",
      action: "Try again.",
    });
    fireEvent.click(screen.getByRole("button", { name: "Scan again" }));
    expect(await screen.findByText(/Couldn't refresh GitHub data/)).toBeTruthy();
    expect(screen.getByText(/Showing data from/)).toBeTruthy();
    expect(screen.getByText("2 open PRs")).toBeTruthy();
  });

  it("says when there are more than it counted, and when checks are unknown", async () => {
    await show({
      state: "ok",
      repo: { owner: "octo-org", name: "app" },
      prs: { open: 100, more: true, drafts: 0, failing: 0, running: 0, unknown: 2 },
    });
    expect(screen.getByText("100+ open PRs")).toBeTruthy();
    expect(screen.getByText("2 PRs: checks unknown")).toBeTruthy();
  });

  it("an offline refresh keeps the last counts, marked as old", async () => {
    await show({
      state: "ok",
      repo: { owner: "octo-org", name: "app" },
      prs: { open: 4, more: false, drafts: 0, failing: 1, running: 0, unknown: 0 },
    });
    githubFn.mockResolvedValue({
      repos: [
        {
          path: "C:\\Sample\\app",
          github: {
            state: "failed",
            title: "Couldn't reach GitHub",
            action: "Check your connection.",
            offline: true,
          },
        },
      ],
      fetchedAt: 1767003600,
    });
    fireEvent.click(screen.getByRole("button", { name: "Scan again" }));
    expect(await screen.findByText(/Offline · from/)).toBeTruthy();
    expect(screen.getByText("4 open PRs")).toBeTruthy();
    expect(screen.getByText("1 PR failing")).toBeTruthy();
  });

  it("shows why GitHub couldn't be read, as text on the card", async () => {
    await show({
      state: "failed",
      title: "GitHub doesn't show octo-org/app to your account",
      action:
        "It may be private to another account, renamed or deleted. Check the repository's origin remote.",
      offline: false,
    });
    expect(screen.getByText("Can't read GitHub")).toBeTruthy();
    expect(screen.getByText("GitHub doesn't show octo-org/app to your account")).toBeTruthy();
    expect(screen.getByText(/Check the repository's origin remote/)).toBeTruthy();
  });

  it("keeps the last counts after visiting Setup, then going offline", async () => {
    await show({
      state: "ok",
      repo: { owner: "octo-org", name: "app" },
      prs: { open: 4, more: false, drafts: 0, failing: 0, running: 0, unknown: 0 },
    });
    fireEvent.click(screen.getByRole("button", { name: "Setup" }));
    await screen.findByRole("heading", { name: "Setup", level: 1 });
    fireEvent.click(screen.getByRole("button", { name: "Repositories" }));
    await screen.findByText("4 open PRs");
    githubFn.mockResolvedValue({
      repos: [
        {
          path: "C:\\Sample\\app",
          github: {
            state: "failed",
            title: "Couldn't reach GitHub",
            action: "Check your connection.",
            offline: true,
          },
        },
      ],
      fetchedAt: 1767003600,
    });
    fireEvent.click(screen.getByRole("button", { name: "Scan again" }));
    expect(await screen.findByText(/Offline · from/)).toBeTruthy();
    expect(screen.getByText("4 open PRs")).toBeTruthy();
  });

  it("a repo that isn't on GitHub doesn't make an offline header look fresh", async () => {
    repos.mockResolvedValue({
      ...one,
      repos: [
        ...one.repos,
        { path: "C:\\Sample\\local", name: "local", kind: "main", folder: "C:\\Sample" },
      ],
    });
    githubFn.mockResolvedValue({
      repos: [
        {
          path: "C:\\Sample\\app",
          github: {
            state: "failed",
            title: "Couldn't reach GitHub",
            action: "Check your connection.",
            offline: true,
          },
        },
        { path: "C:\\Sample\\local", github: { state: "notGithub" } },
      ],
      fetchedAt: 1767000000,
    });
    renderApp("repos");
    expect(await screen.findByText(/· GitHub unreachable/)).toBeTruthy();
    expect(screen.queryByText(/· GitHub (?!unreachable)/)).toBeNull();
  });
});

describe("Pull requests screen", () => {
  const twoRepos = {
    repos: [
      { path: "C:\\Sample\\app", name: "app", kind: "main", folder: "C:\\Sample" },
      { path: "C:\\Sample\\site", name: "site", kind: "main", folder: "C:\\Sample" },
    ],
    problems: [],
    truncated: [],
    folders: 1,
    scannedAt: 1767000000,
  };
  const pull = (over: object) => ({
    number: 1,
    title: "A change",
    url: "https://github.com/octo-org/app/pull/1",
    head: "feature/x",
    base: "main",
    author: "octo-sample",
    authorIsBot: false,
    draft: false,
    updatedAt: "2026-12-29T10:00:00Z",
    checks: { passed: 2, failed: 0, running: 0, unknown: 0, failedNames: [] },
    blockers: [],
    unclear: [],
    state: "ready",
    ...over,
  });
  const ok = (pulls: object[]) => ({
    state: "ok",
    repo: { owner: "octo-org", name: "x" },
    prs: { open: pulls.length, more: false, drafts: 0, failing: 0, running: 0, unknown: 0 },
    pulls,
  });
  const offline = {
    state: "failed",
    title: "Couldn't reach GitHub",
    action: "Check your connection.",
    offline: true,
  };
  const appPulls = [
    pull({ number: 11, title: "Add search" }),
    pull({
      number: 12,
      title: "Fix login",
      author: "someone-else",
      state: "blocked",
      blockers: [{ kind: "checksFailing" }, { kind: "behindBase" }],
      checks: { passed: 1, failed: 1, running: 0, unknown: 0, failedNames: ["lint"] },
    }),
    pull({
      number: 13,
      title: "New flow",
      state: "unclear",
      unclear: [{ kind: "stillChecking" }],
    }),
    pull({
      number: 14,
      title: "Bump deps",
      author: "app/dependabot",
      authorIsBot: true,
      state: "draft",
      draft: true,
      blockers: [{ kind: "draft" }],
    }),
  ];
  const showPulls = async (github: { path: string; github: object }[]) => {
    repos.mockResolvedValue(twoRepos);
    githubFn.mockResolvedValue({ repos: github, fetchedAt: 1767000000 });
    renderApp("pulls");
    await screen.findByRole("heading", { name: "Pull requests", level: 1 });
  };

  it("groups pull requests by state and says what blocks each in words", async () => {
    await showPulls([
      { path: "C:\\Sample\\app", github: ok(appPulls) },
      { path: "C:\\Sample\\site", github: { state: "notGithub" } },
    ]);
    const titles = (await screen.findAllByRole("heading", { level: 2 })).map((h) => h.textContent);
    expect(titles).toEqual([
      expect.stringContaining("Blocked"),
      expect.stringContaining("Not sure yet"),
      expect.stringContaining("Ready to merge"),
      expect.stringContaining("Drafts"),
    ]);
    const blocked = within(screen.getByRole("region", { name: /Blocked/ }));
    expect(blocked.getByText("Fix login")).toBeTruthy();
    expect(blocked.getByText("Failing: lint")).toBeTruthy();
    expect(blocked.getByText("Behind main")).toBeTruthy();
    // "Still checking" is never shown as ready.
    const unclear = within(screen.getByRole("region", { name: /Not sure yet/ }));
    expect(unclear.getByText("New flow")).toBeTruthy();
    expect(unclear.getByText("GitHub is still checking")).toBeTruthy();
    const ready = within(screen.getByRole("region", { name: /Ready to merge/ }));
    expect(ready.queryByText("New flow")).toBeNull();
    expect(ready.getByText("Add search")).toBeTruthy();
    expect(screen.getByText("bot")).toBeTruthy();
    expect(screen.getByText(/4 open pull requests/)).toBeTruthy();
  });

  it("filters by search and by your own pull requests", async () => {
    invoke.mockResolvedValue(allGood);
    await showPulls([{ path: "C:\\Sample\\app", github: ok(appPulls) }]);
    await screen.findByText("Add search");
    fireEvent.change(screen.getByRole("searchbox", { name: "Search pull requests" }), {
      target: { value: "login" },
    });
    expect(screen.getByText("Fix login")).toBeTruthy();
    expect(screen.queryByText("Add search")).toBeNull();
    fireEvent.change(screen.getByRole("searchbox"), { target: { value: "" } });
    const mine = screen.getByRole("button", { name: "Mine" });
    await waitFor(() => expect(mine.getAttribute("aria-disabled")).toBe("false"));
    fireEvent.click(mine);
    expect(mine.getAttribute("aria-pressed")).toBe("true");
    expect(screen.queryByText("Fix login")).toBeNull();
    expect(screen.getByText("Add search")).toBeTruthy();
    // A filter that hides pull requests always says so.
    expect(screen.getByText("2 of 4 shown")).toBeTruthy();
    expect(screen.getByText(/only yours/)).toBeTruthy();
    fireEvent.change(screen.getByRole("searchbox"), { target: { value: "nothing-like-this" } });
    expect(screen.getByText("No pull requests match")).toBeTruthy();
    fireEvent.click(screen.getByRole("button", { name: "Clear filters" }));
    expect(screen.getByText("Fix login")).toBeTruthy();
  });

  it("Mine is unavailable while your account isn't known", async () => {
    await showPulls([{ path: "C:\\Sample\\app", github: ok(appPulls) }]);
    await screen.findByText("Add search");
    const mine = screen.getByRole("button", { name: "Mine" });
    expect(mine.getAttribute("aria-disabled")).toBe("true");
    fireEvent.click(mine);
    expect(mine.getAttribute("aria-pressed")).toBe("false");
    expect(screen.getByText("Fix login")).toBeTruthy();
  });

  it("lists repositories it couldn't read, never hiding them", async () => {
    await showPulls([
      { path: "C:\\Sample\\app", github: ok([]) },
      {
        path: "C:\\Sample\\site",
        github: {
          state: "failed",
          title: "GitHub doesn't show octo-org/site to your account",
          action: "Check the repository's origin remote.",
          offline: false,
        },
      },
    ]);
    expect(await screen.findByText(/1 repository's pull requests couldn't be read/)).toBeTruthy();
    expect(screen.getByText(/doesn't show octo-org\/site/)).toBeTruthy();
    // Not "No open pull requests": one repository wasn't read.
    expect(screen.queryByText("No open pull requests")).toBeNull();
  });

  it("says when there are no open pull requests, or nothing is on GitHub", async () => {
    await showPulls([
      { path: "C:\\Sample\\app", github: ok([]) },
      { path: "C:\\Sample\\site", github: ok([]) },
    ]);
    expect(await screen.findByText("No open pull requests")).toBeTruthy();
    cleanup();
    await showPulls([
      { path: "C:\\Sample\\app", github: { state: "notGithub" } },
      { path: "C:\\Sample\\site", github: { state: "notGithub" } },
    ]);
    expect(await screen.findByText("None of your repositories are on GitHub")).toBeTruthy();
  });

  it("an offline refresh here keeps the last pull requests, marked as old, on both screens", async () => {
    await showPulls([{ path: "C:\\Sample\\app", github: ok(appPulls) }]);
    await screen.findByText("Add search");
    githubFn.mockResolvedValue({
      repos: [{ path: "C:\\Sample\\app", github: offline }],
      fetchedAt: 1767003600,
    });
    fireEvent.click(screen.getByRole("button", { name: "Refresh" }));
    expect((await screen.findAllByText(/Offline · from/)).length).toBe(4);
    expect(screen.getByText("Add search")).toBeTruthy();
    expect(screen.getByText(/GitHub unreachable/)).toBeTruthy();
    // The Repositories screen mounts with the offline reading already
    // cached and still shows the earlier counts, marked as old.
    statuses.mockResolvedValue({ repos: [], checkedAt: 1767003600 });
    fireEvent.click(screen.getByRole("button", { name: "Repositories" }));
    expect(await screen.findByText(/Offline · from/)).toBeTruthy();
    expect(screen.getByText("4 open PRs")).toBeTruthy();
  });

  it("is reached with Ctrl+2 and its title takes focus", async () => {
    await showPulls([{ path: "C:\\Sample\\app", github: ok(appPulls) }]);
    fireEvent.keyDown(window, { key: "5", ctrlKey: true });
    await screen.findByRole("heading", { name: "Setup", level: 1 });
    fireEvent.keyDown(window, { key: "2", ctrlKey: true });
    const title = await screen.findByRole("heading", { name: "Pull requests", level: 1 });
    await waitFor(() => expect(document.activeElement).toBe(title));
  });

  it("opens a pull request on GitHub from its title, and says why if it can't", async () => {
    invoke.mockImplementation(async (cmd: string) => {
      if (cmd === "pull_open") return null;
      return allGood;
    });
    await showPulls([{ path: "C:\\Sample\\app", github: ok(appPulls) }]);
    fireEvent.click(await screen.findByRole("button", { name: /^Add search/ }));
    await waitFor(() =>
      expect(invoke).toHaveBeenCalledWith("pull_open", {
        url: "https://github.com/octo-org/app/pull/1",
      }),
    );
    invoke.mockImplementation(async (cmd: string) => {
      if (cmd === "pull_open")
        throw {
          title: "Windows couldn't open the browser (no handler)",
          action: "Check that a default browser is set in Windows Settings.",
        };
      return allGood;
    });
    fireEvent.click(screen.getByRole("button", { name: /^Fix login/ }));
    expect(await screen.findByText(/Windows couldn't open the browser/)).toBeTruthy();
    expect(screen.getByText(/default browser is set/)).toBeTruthy();
    // The next open that works clears the message.
    invoke.mockImplementation(async (cmd: string) => (cmd === "pull_open" ? null : allGood));
    fireEvent.click(screen.getByRole("button", { name: /^Add search/ }));
    await waitFor(() => expect(screen.queryByText(/Windows couldn't open the browser/)).toBeNull());
  });
});

describe("Branches screen", () => {
  const twoRepos = {
    repos: [
      { path: "C:\\Sample\\app", name: "app", kind: "main", folder: "C:\\Sample" },
      { path: "C:\\Sample\\site", name: "site", kind: "main", folder: "C:\\Sample" },
    ],
    problems: [],
    truncated: [],
    folders: 1,
    scannedAt: 1767000000,
  };
  const bases = {
    workingName: "develop",
    workingRef: "refs/remotes/origin/develop",
    mainName: "main",
    mainRef: "refs/remotes/origin/main",
  };
  const branch = (over: object) => ({
    name: "feature/x",
    place: "both",
    vsGithub: { kind: "tracking", ahead: 0, behind: 0 },
    current: false,
    worktree: null,
    worktreeMissing: false,
    merged: { kind: "no" },
    reachedMain: false,
    vsWorking: { ahead: 2, behind: 1 },
    lastCommit: { at: 1767000000, author: "Octo Cat", subject: "Add things" },
    ...over,
  });
  const reading = (over: object = {}) => ({
    state: "ok",
    list: {
      bases,
      unparsed: 0,
      githubKnown: true,
      branches: [
        branch({ name: "develop", merged: { kind: "base" }, current: true, vsWorking: null }),
        branch({ name: "feature/search", vsGithub: { kind: "tracking", ahead: 2, behind: 0 } }),
        branch({
          name: "fix/merged",
          place: "local",
          vsGithub: { kind: "notTracking" },
          merged: { kind: "byAncestry" },
          worktree: "C:/Work/app-fix",
          vsWorking: { ahead: 0, behind: 3 },
        }),
        branch({
          name: "feat/squashed",
          place: "github",
          vsGithub: null,
          merged: { kind: "byPullRequest", number: 12 },
          reachedMain: null,
        }),
      ],
    },
    fetched: { kind: "at", at: 1767000000 },
    mergedPrs: { state: "read", complete: true },
    readAt: 1767003600,
    ...over,
  });
  const showBranches = async (reply: object) => {
    repos.mockResolvedValue(twoRepos);
    branchesFn.mockResolvedValue(reply);
    renderApp("branches");
    await screen.findByRole("heading", { name: "Branches", level: 1 });
  };

  it("lists every branch with where it lives and whether it's merged", async () => {
    await showBranches(reading());
    const row = (name: string) =>
      within(screen.getByRole("rowheader", { name: new RegExp(`^${name}`) }).closest("tr")!);
    await screen.findByRole("rowheader", { name: /^feature\/search/ });
    expect(branchesFn).toHaveBeenCalledWith("repo_branches", { path: "C:\\Sample\\app" });
    expect(row("feature/search").getByText("Both")).toBeTruthy();
    expect(row("feature/search").getByText("↑2")).toBeTruthy();
    expect(row("feature/search").getByText("Not merged")).toBeTruthy();
    expect(row("fix/merged").getByText("This PC only")).toBeTruthy();
    expect(row("fix/merged").getByText("Merged")).toBeTruthy();
    expect(row("fix/merged").getByText("open in app-fix")).toBeTruthy();
    expect(row("feat/squashed").getByText("GitHub only")).toBeTruthy();
    expect(row("feat/squashed").getByText("Merged (PR #12)")).toBeTruthy();
    expect(row("develop").getByText("checked out here")).toBeTruthy();
    expect(document.querySelector(".page-meta")?.textContent).toMatch(
      /4 branches, compared with develop/,
    );
    expect(screen.getByText(/GitHub as of/)).toBeTruthy();
  });

  it("filters and sorts", async () => {
    await showBranches(reading());
    await screen.findByRole("rowheader", { name: /^feature\/search/ });
    fireEvent.click(screen.getByRole("button", { name: "Not merged" }));
    expect(screen.queryByRole("rowheader", { name: /^fix\/merged/ })).toBeNull();
    expect(screen.getByText("1 of 4 shown")).toBeTruthy();
    fireEvent.click(screen.getByRole("button", { name: "Show all" }));
    fireEvent.click(screen.getByRole("button", { name: "This PC only" }));
    expect(screen.getAllByRole("rowheader").map((h) => h.textContent)).toEqual([
      expect.stringContaining("fix/merged"),
    ]);
    fireEvent.click(screen.getByRole("button", { name: "All" }));
    fireEvent.click(screen.getByRole("button", { name: "Branch" }));
    expect(screen.getAllByRole("rowheader")[0]?.textContent).toContain("develop");
    expect(screen.getByRole("columnheader", { name: /Branch/ }).getAttribute("aria-sort")).toBe(
      "ascending",
    );
    fireEvent.change(screen.getByRole("searchbox", { name: "Search branches" }), {
      target: { value: "nothing-like-this" },
    });
    expect(screen.getByText("No branches match")).toBeTruthy();
  });

  it("says what it couldn't tell: merged pull requests, never fetched, no GitHub", async () => {
    await showBranches(
      reading({
        mergedPrs: {
          state: "failed",
          title: "The GitHub CLI isn't signed in",
          action: "Run `gh auth login` in a terminal, then press F5.",
          offline: false,
        },
        fetched: { kind: "never" },
        list: { ...reading().list, githubKnown: false },
      }),
    );
    expect(await screen.findByText(/may show as not merged/)).toBeTruthy();
    expect(screen.getByText("gh auth login")).toBeTruthy();
    expect(screen.getByText("Never fetched")).toBeTruthy();
    expect(
      within(screen.getByRole("alert")).getByText(/No GitHub branches are known/),
    ).toBeTruthy();
    // Without GitHub, "This PC only" isn't claimed.
    const table = within(document.querySelector(".branch-table tbody") as HTMLElement);
    expect(table.queryByText("This PC only")).toBeNull();
    expect(table.getByText("This PC")).toBeTruthy();
  });

  it("switches repository and remembers it", async () => {
    await showBranches(reading());
    await screen.findByRole("rowheader", { name: /^feature\/search/ });
    fireEvent.change(screen.getByRole("combobox", { name: "Repository" }), {
      target: { value: "C:\\Sample\\site" },
    });
    await waitFor(() =>
      expect(branchesFn).toHaveBeenCalledWith("repo_branches", { path: "C:\\Sample\\site" }),
    );
    expect(localStorage.getItem("overlook.branchesRepo")).toBe("C:\\Sample\\site");
  });

  it("a remembered repository that's gone falls back to the first one", async () => {
    localStorage.setItem("overlook.branchesRepo", "C:\\Gone\\old");
    await showBranches(reading());
    await waitFor(() =>
      expect(branchesFn).toHaveBeenCalledWith("repo_branches", { path: "C:\\Sample\\app" }),
    );
    expect(branchesFn).not.toHaveBeenCalledWith("repo_branches", { path: "C:\\Gone\\old" });
  });

  it("a repository's name on Repositories opens its branches", async () => {
    repos.mockResolvedValue(twoRepos);
    branchesFn.mockResolvedValue(reading());
    renderApp("repos");
    fireEvent.click(await screen.findByRole("button", { name: /^site: show its branches/ }));
    expect(await screen.findByRole("heading", { name: "Branches", level: 1 })).toBeTruthy();
    await waitFor(() =>
      expect(branchesFn).toHaveBeenCalledWith("repo_branches", { path: "C:\\Sample\\site" }),
    );
  });

  it("Fetch updates GitHub's branches, then reads them again; failures say what to do", async () => {
    await showBranches(reading());
    await screen.findByRole("rowheader", { name: /^feature\/search/ });
    fetchFn.mockResolvedValue({ state: "done" });
    const calls = branchesFn.mock.calls.length;
    fireEvent.click(screen.getByRole("button", { name: "Fetch" }));
    await waitFor(() =>
      expect(fetchFn).toHaveBeenCalledWith("repo_fetch", { path: "C:\\Sample\\app" }),
    );
    await waitFor(() => expect(branchesFn.mock.calls.length).toBeGreaterThan(calls));
    fetchFn.mockResolvedValue({
      state: "failed",
      title: "Couldn't reach GitHub",
      action: "Check your connection, then press Fetch again.",
    });
    fireEvent.click(screen.getByRole("button", { name: "Fetch" }));
    expect(await screen.findByText("Couldn't reach GitHub")).toBeTruthy();
    expect(screen.getByText(/press Fetch again/)).toBeTruthy();
  });

  it("shows why a repository's branches couldn't be read", async () => {
    await showBranches({
      state: "failed",
      title: "This Git is too old to compare branches (Overlook needs Git 2.41 or newer)",
      action: "Update Git for Windows (`winget upgrade Git.Git`), then press F5.",
    });
    expect(await screen.findByText(/needs Git 2.41 or newer/)).toBeTruthy();
    expect(screen.getByText("winget upgrade Git.Git")).toBeTruthy();
  });
});

describe("Graph screen", () => {
  const twoRepos = {
    repos: [
      { path: "C:\\Sample\\app", name: "app", kind: "main", folder: "C:\\Sample" },
      { path: "C:\\Sample\\site", name: "site", kind: "main", folder: "C:\\Sample" },
    ],
    problems: [],
    truncated: [],
    folders: 1,
    scannedAt: 1767000000,
  };
  const c = (n: number, over: object = {}) => ({
    oid: `c0ffee${n}`.padEnd(40, "0"),
    parents: [`c0ffee${n + 1}`.padEnd(40, "0")],
    author: "Octo Cat",
    at: 1767000000 - n * 3600,
    subject: `Commit ${n}`,
    refs: [],
    lane: 0,
    color: 0,
    lines: [{ from: 0, to: 0, color: 0 }],
    merge: false,
    ...over,
  });
  const reading = (more = true) => ({
    state: "ok",
    graph: {
      commits: [
        c(1, {
          refs: [
            { name: "develop", kind: "head" },
            { name: "develop", kind: "github" },
          ],
          merge: true,
          subject: "Merge feature/search",
        }),
        c(2, { refs: [{ name: "feature/search", kind: "github" }], lane: 1 }),
        c(3, { refs: [{ name: "v1.0", kind: "tag" }] }),
      ],
      width: 2,
      more,
      unparsed: 0,
    },
    readAt: 1767003600,
  });
  const showGraph = async (reply: object) => {
    repos.mockResolvedValue(twoRepos);
    graphFn.mockResolvedValue(reply);
    renderApp("graph");
    await screen.findByRole("heading", { name: "Graph", level: 1 });
  };

  it("lists commits with their branch labels", async () => {
    await showGraph(reading());
    expect(await screen.findByText("Merge feature/search")).toBeTruthy();
    expect(graphFn).toHaveBeenCalledWith("repo_graph", { path: "C:\\Sample\\app", limit: 300 });
    // The checked-out branch shows its name, marked as checked out.
    expect(screen.getByTitle("develop: checked out here").textContent).toMatch(/^develop/);
    expect(screen.getByText("origin/develop")).toBeTruthy();
    expect(screen.getByText("origin/feature/search")).toBeTruthy();
    expect(screen.getByText("tag v1.0")).toBeTruthy();
    expect(screen.getByText("c0ffee1")).toBeTruthy();
    expect(document.querySelector(".page-meta")?.textContent).toMatch(/3 commits, newest first/);
  });

  it("shows 300 more on request, keeping the list meanwhile", async () => {
    await showGraph(reading());
    await screen.findByText("Merge feature/search");
    fireEvent.click(screen.getByRole("button", { name: "Show 300 more" }));
    await waitFor(() =>
      expect(graphFn).toHaveBeenCalledWith("repo_graph", { path: "C:\\Sample\\app", limit: 600 }),
    );
    expect(screen.getByText("Merge feature/search")).toBeTruthy();
  });

  it("says why the history couldn't be read", async () => {
    await showGraph({
      state: "failed",
      title: "Git couldn't read the history",
      action: "Run `git log` in this folder to see what's wrong, then press F5.",
    });
    expect(await screen.findByText("Git couldn't read the history")).toBeTruthy();
    expect(screen.getByText("git log")).toBeTruthy();
  });

  it("is reached with Ctrl+4", async () => {
    await showGraph(reading());
    fireEvent.keyDown(window, { key: "5", ctrlKey: true });
    await screen.findByRole("heading", { name: "Setup", level: 1 });
    fireEvent.keyDown(window, { key: "4", ctrlKey: true });
    expect(await screen.findByRole("heading", { name: "Graph", level: 1 })).toBeTruthy();
  });

  it("'Show in graph' on Branches opens the graph at that branch", async () => {
    repos.mockResolvedValue(twoRepos);
    graphFn.mockResolvedValue(reading());
    branchesFn.mockResolvedValue({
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
          {
            name: "feature/search",
            place: "github",
            vsGithub: null,
            current: false,
            worktree: null,
            worktreeMissing: false,
            merged: { kind: "no" },
            reachedMain: false,
            vsWorking: { ahead: 1, behind: 0 },
            lastCommit: { at: 1767000000, author: "Octo Cat", subject: "Search" },
          },
        ],
      },
      fetched: { kind: "at", at: 1767000000 },
      mergedPrs: { state: "read", complete: true },
      readAt: 1767003600,
    });
    renderApp("branches");
    fireEvent.click(
      await screen.findByRole("button", { name: "Show feature/search in the graph" }),
    );
    expect(await screen.findByRole("heading", { name: "Graph", level: 1 })).toBeTruthy();
    await waitFor(() =>
      expect(document.querySelector(".graph-highlight")?.textContent).toContain(
        "origin/feature/search",
      ),
    );
  });

  it("says when the branch isn't in the loaded commits", async () => {
    repos.mockResolvedValue(twoRepos);
    graphFn.mockResolvedValue(reading());
    branchesFn.mockResolvedValue({
      state: "ok",
      list: {
        bases: {
          workingName: "main",
          workingRef: "refs/heads/main",
          mainName: "main",
          mainRef: "refs/heads/main",
        },
        unparsed: 0,
        githubKnown: true,
        branches: [
          {
            name: "old/far-away",
            place: "local",
            vsGithub: { kind: "notTracking" },
            current: false,
            worktree: null,
            worktreeMissing: false,
            merged: { kind: "no" },
            reachedMain: null,
            vsWorking: { ahead: 1, behind: 90 },
            lastCommit: { at: 1700000000, author: "Octo Cat", subject: "Old" },
          },
        ],
      },
      fetched: { kind: "never" },
      mergedPrs: { state: "notGithub" },
      readAt: 1767003600,
    });
    renderApp("branches");
    fireEvent.click(await screen.findByRole("button", { name: "Show old/far-away in the graph" }));
    expect(await screen.findByText(/old\/far-away isn't in the newest 3 commits/)).toBeTruthy();
    expect(screen.getByRole("button", { name: "Show more" })).toBeTruthy();
  });

  // M4 milestone review: Fetch refreshes the graph; Show more stops at the cap.
  const emptyBranches = {
    state: "ok",
    list: {
      bases: {
        workingName: "main",
        workingRef: "refs/heads/main",
        mainName: "main",
        mainRef: "refs/heads/main",
      },
      unparsed: 0,
      githubKnown: true,
      branches: [],
    },
    fetched: { kind: "never" },
    mergedPrs: { state: "notGithub" },
    readAt: 1767003600,
  };

  it("a Fetch on Branches makes the graph read again", async () => {
    await showGraph(reading());
    await screen.findByText("Merge feature/search");
    const before = graphFn.mock.calls.length;
    branchesFn.mockResolvedValue(emptyBranches);
    fetchFn.mockResolvedValue({ state: "done" });
    fireEvent.click(screen.getByRole("button", { name: "Branches" }));
    await screen.findByRole("heading", { name: "Branches", level: 1 });
    fireEvent.click(await screen.findByRole("button", { name: "Fetch" }));
    await waitFor(() =>
      expect(fetchFn).toHaveBeenCalledWith("repo_fetch", { path: "C:\\Sample\\app" }),
    );
    fireEvent.click(screen.getByRole("button", { name: "Graph" }));
    await screen.findByRole("heading", { name: "Graph", level: 1 });
    await waitFor(() => expect(graphFn.mock.calls.length).toBeGreaterThan(before));
  });

  it("stops offering more at the newest 3000 commits", async () => {
    await showGraph(reading());
    await screen.findByText("Merge feature/search");
    for (let limit = 600; limit <= 3000; limit += 300) {
      fireEvent.click(await screen.findByRole("button", { name: "Show 300 more" }));
      await waitFor(() =>
        expect(graphFn).toHaveBeenCalledWith("repo_graph", { path: "C:\\Sample\\app", limit }),
      );
      await waitFor(() => expect(screen.queryByRole("button", { name: "Reading…" })).toBeNull());
    }
    expect(await screen.findByText("Showing the newest 3000 commits")).toBeTruthy();
    expect(screen.queryByRole("button", { name: "Show 300 more" })).toBeNull();
    expect(graphFn).not.toHaveBeenCalledWith("repo_graph", {
      path: "C:\\Sample\\app",
      limit: 3300,
    });
  });

  it("while the last page is reading, it says Reading…, not the cap line", async () => {
    await showGraph(reading());
    await screen.findByText("Merge feature/search");
    for (let limit = 600; limit <= 2700; limit += 300) {
      fireEvent.click(await screen.findByRole("button", { name: "Show 300 more" }));
      await waitFor(() =>
        expect(graphFn).toHaveBeenCalledWith("repo_graph", { path: "C:\\Sample\\app", limit }),
      );
      await waitFor(() => expect(screen.queryByRole("button", { name: "Reading…" })).toBeNull());
    }
    // The 3000 read never answers.
    graphFn.mockImplementation(() => new Promise(() => {}));
    fireEvent.click(await screen.findByRole("button", { name: "Show 300 more" }));
    // The bottom button stays, saying Reading… (the header's Refresh says it too).
    await waitFor(() =>
      expect(document.querySelector(".graph-more")?.textContent).toContain("Reading…"),
    );
    expect(screen.queryByText("Showing the newest 3000 commits")).toBeNull();
  });

  it("the not-found notice stops offering more at the cap", async () => {
    repos.mockResolvedValue(twoRepos);
    graphFn.mockResolvedValue(reading());
    branchesFn.mockResolvedValue({
      ...emptyBranches,
      list: {
        ...emptyBranches.list,
        branches: [
          {
            name: "old/far-away",
            place: "local",
            vsGithub: { kind: "notTracking" },
            current: false,
            worktree: null,
            worktreeMissing: false,
            merged: { kind: "no" },
            reachedMain: null,
            vsWorking: { ahead: 1, behind: 90 },
            lastCommit: { at: 1700000000, author: "Octo Cat", subject: "Old" },
          },
        ],
      },
    });
    renderApp("branches");
    fireEvent.click(await screen.findByRole("button", { name: "Show old/far-away in the graph" }));
    await screen.findByText(/old\/far-away isn't in the newest/);
    for (let limit = 600; limit <= 3000; limit += 300) {
      fireEvent.click(await screen.findByRole("button", { name: "Show more" }));
      await waitFor(() =>
        expect(graphFn).toHaveBeenCalledWith("repo_graph", { path: "C:\\Sample\\app", limit }),
      );
      await waitFor(() => expect(screen.queryByRole("button", { name: "Reading…" })).toBeNull());
    }
    expect(screen.getByText(/old\/far-away isn't in the newest/)).toBeTruthy();
    expect(screen.queryByRole("button", { name: "Show more" })).toBeNull();
  });

  // Review of PR #61: the Branches → Graph handoff and the guarded links.
  const branchesReply = (name: string, place = "github") => ({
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
        {
          name,
          place,
          vsGithub: null,
          current: false,
          worktree: null,
          worktreeMissing: false,
          merged: { kind: "no" },
          reachedMain: false,
          vsWorking: { ahead: 1, behind: 0 },
          lastCommit: { at: 1767000000, author: "Octo Cat", subject: "Work" },
        },
      ],
    },
    fetched: { kind: "at", at: 1767000000 },
    mergedPrs: { state: "read", complete: true },
    readAt: 1767003600,
  });

  it("'Show in graph' focuses the row even when the graph was already read", async () => {
    const scrolled = vi.fn();
    Element.prototype.scrollIntoView = scrolled;
    repos.mockResolvedValue(twoRepos);
    graphFn.mockResolvedValue(reading());
    branchesFn.mockResolvedValue(branchesReply("feature/search"));
    renderApp("graph");
    await screen.findByText("Merge feature/search");
    fireEvent.click(screen.getByRole("button", { name: "Branches" } as never));
    fireEvent.click(
      await screen.findByRole("button", { name: "Show feature/search in the graph" }),
    );
    await screen.findByRole("heading", { name: "Graph", level: 1 });
    await waitFor(() => {
      const row = document.querySelector(".graph-highlight");
      expect(row?.textContent).toContain("origin/feature/search");
      expect(document.activeElement).toBe(row);
    });
    expect(scrolled).toHaveBeenCalled();
  });

  it("forgets the branch asked for after leaving the Graph screen", async () => {
    Element.prototype.scrollIntoView = vi.fn();
    repos.mockResolvedValue(twoRepos);
    graphFn.mockResolvedValue(reading());
    branchesFn.mockResolvedValue(branchesReply("old/far-away", "local"));
    renderApp("branches");
    fireEvent.click(await screen.findByRole("button", { name: "Show old/far-away in the graph" }));
    expect(await screen.findByText(/old\/far-away isn't in the newest/)).toBeTruthy();
    // To Branches, another repository, back to the graph: nothing claimed.
    fireEvent.keyDown(window, { key: "3", ctrlKey: true });
    fireEvent.change(await screen.findByRole("combobox", { name: "Repository" }), {
      target: { value: "C:\\Sample\\site" },
    });
    fireEvent.keyDown(window, { key: "4", ctrlKey: true });
    await screen.findByRole("heading", { name: "Graph", level: 1 });
    await waitFor(() =>
      expect(graphFn).toHaveBeenCalledWith("repo_graph", { path: "C:\\Sample\\site", limit: 300 }),
    );
    await screen.findByText("Merge feature/search");
    expect(screen.queryByText(/isn't in the newest/)).toBeNull();
    expect(document.querySelector(".graph-highlight")).toBeNull();
  });

  it("a later visit to the graph doesn't highlight the old branch again", async () => {
    Element.prototype.scrollIntoView = vi.fn();
    repos.mockResolvedValue(twoRepos);
    graphFn.mockResolvedValue(reading());
    branchesFn.mockResolvedValue(branchesReply("feature/search"));
    renderApp("branches");
    fireEvent.click(
      await screen.findByRole("button", { name: "Show feature/search in the graph" }),
    );
    await waitFor(() => expect(document.querySelector(".graph-highlight")).not.toBeNull());
    fireEvent.keyDown(window, { key: "3", ctrlKey: true });
    await screen.findByRole("heading", { name: "Branches", level: 1 });
    fireEvent.keyDown(window, { key: "4", ctrlKey: true });
    await screen.findByText("Merge feature/search");
    expect(document.querySelector(".graph-highlight")).toBeNull();
  });

  it("the not-found notice's Show more asks for one larger page at a time", async () => {
    Element.prototype.scrollIntoView = vi.fn();
    repos.mockResolvedValue(twoRepos);
    graphFn.mockImplementation(async (_cmd: string, args: { limit: number }) =>
      args.limit === 300 ? reading() : new Promise(() => {}),
    );
    branchesFn.mockResolvedValue(branchesReply("old/far-away", "local"));
    renderApp("branches");
    fireEvent.click(await screen.findByRole("button", { name: "Show old/far-away in the graph" }));
    await screen.findByText(/old\/far-away isn't in the newest/);
    const more = screen.getByRole("button", { name: "Show more" });
    fireEvent.click(more);
    // A second click while it reads (the notice's own link, now busy).
    await waitFor(() => expect(more.textContent).toBe("Reading…"));
    expect(more.getAttribute("aria-disabled")).toBe("true");
    fireEvent.click(more);
    await waitFor(() =>
      expect(graphFn).toHaveBeenCalledWith("repo_graph", { path: "C:\\Sample\\app", limit: 600 }),
    );
    expect(graphFn).not.toHaveBeenCalledWith("repo_graph", {
      path: "C:\\Sample\\app",
      limit: 900,
    });
  });

  it("Show more adds the older commits without repeating any", async () => {
    repos.mockResolvedValue(twoRepos);
    graphFn.mockImplementation(async (_cmd: string, args: { limit: number }) =>
      args.limit === 300
        ? reading()
        : {
            ...reading(false),
            graph: {
              ...reading(false).graph,
              commits: [...reading().graph.commits, c(4), c(5, { lines: [] })],
            },
          },
    );
    renderApp("graph");
    await screen.findByText("Merge feature/search");
    fireEvent.click(screen.getByRole("button", { name: "Show 300 more" }));
    await screen.findByText("Commit 5");
    for (const s of ["Merge feature/search", "Commit 2", "Commit 3", "Commit 4", "Commit 5"]) {
      expect(screen.getAllByText(s)).toHaveLength(1);
    }
    expect(document.querySelectorAll(".graph-table tbody tr")).toHaveLength(5);
  });

  it("an unknown date, unread lines and lanes past the tenth say so", async () => {
    const wide = reading(false);
    wide.graph.width = 13;
    wide.graph.unparsed = 2;
    wide.graph.commits = [
      c(1, { lines: [{ from: 0, to: 0, color: 0 }] }),
      c(2, { at: null, lane: 11, lines: [{ from: 0, to: 0, color: 0 }] }),
      c(3, { lines: [] }),
    ] as never;
    await showGraph(wide);
    await screen.findByText("Commit 1");
    expect(screen.getByText("Unknown")).toBeTruthy();
    expect(screen.getByText(/2 lines from Git couldn't be read/)).toBeTruthy();
    expect(screen.getByText("+3")).toBeTruthy();
    expect(screen.getByText("(on a lane not drawn)")).toBeTruthy();
  });

  it("draws a merge as a ring and the last row's lane straight down", async () => {
    const r = reading(true);
    r.graph.commits = [
      c(1, {
        merge: true,
        lines: [
          { from: 0, to: 0, color: 0 },
          { from: 0, to: 1, color: 1 },
        ],
      }),
      c(2, {
        lane: 1,
        lines: [
          { from: 1, to: 0, color: 1 },
          { from: 0, to: 0, color: 0 },
        ],
      }),
      c(3, { lines: [{ from: 0, to: 0, color: 0 }] }),
    ] as never;
    await showGraph(r);
    await screen.findByText("Commit 3");
    const rows = document.querySelectorAll(".graph-table tbody tr");
    const ring = rows[0]?.querySelector("circle");
    expect(ring?.getAttribute("fill")).toBe("var(--surface)");
    // The last row continues below the window: a straight line to the edge.
    const stub = [...(rows[2]?.querySelectorAll("line") ?? [])].find(
      (l) => l.getAttribute("y1") === "14" && l.getAttribute("y2") === "28",
    );
    expect(stub?.getAttribute("x1")).toBe(stub?.getAttribute("x2"));
  });
});
