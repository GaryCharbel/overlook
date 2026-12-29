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
vi.mock("@tauri-apps/api/core", () => ({
  invoke: (cmd: string, args?: unknown) =>
    cmd.startsWith("folders_")
      ? folders(cmd, args)
      : cmd === "repos_discover"
        ? repos(cmd, args)
        : invoke(cmd, args),
}));

function renderApp(initialRoute: "setup" | "repos" = "setup") {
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
    expect(await screen.findByRole("heading", { name: "app" })).toBeTruthy();
    expect(screen.getByText("Worktree")).toBeTruthy();
    expect(screen.getByText("2")).toBeTruthy();
    expect(screen.getByText(/in 1 folder/)).toBeTruthy();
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

  it("scans again after a folder is removed", async () => {
    repos.mockResolvedValue(sample());
    folders.mockImplementation(async (cmd: string) =>
      cmd === "folders_remove" ? [] : [{ path: "C:\\Sample", state: "ok" }],
    );
    renderApp("repos");
    expect(await screen.findByRole("heading", { name: "app" })).toBeTruthy();
    expect(repos).toHaveBeenCalledTimes(1);
    fireEvent.click(screen.getByRole("button", { name: "Setup" }));
    fireEvent.click(await screen.findByRole("button", { name: "Remove C:\\Sample" }));
    await screen.findByText("No folders yet");
    // Back on Repositories, the stale list is scanned again (not served from cache).
    fireEvent.click(screen.getByRole("button", { name: "Repositories" }));
    await waitFor(() => expect(repos).toHaveBeenCalledTimes(2));
  });
});
