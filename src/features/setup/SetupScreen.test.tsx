// @vitest-environment jsdom
import { QueryClient } from "@tanstack/react-query";
import { cleanup, fireEvent, render, screen, waitFor, within } from "@testing-library/react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import App from "../../App";
import type { ToolsReport } from "../../api/tools";

const invoke = vi.fn();
vi.mock("@tauri-apps/api/core", () => ({ invoke: (...a: unknown[]) => invoke(...a) }));

function renderApp() {
  const client = new QueryClient({ defaultOptions: { queries: { retry: false } } });
  return render(<App client={client} />);
}

beforeEach(() => {
  Object.defineProperty(window, "__TAURI_INTERNALS__", { value: {}, configurable: true });
  window.matchMedia = vi.fn().mockReturnValue({
    matches: false,
    addEventListener: vi.fn(),
    removeEventListener: vi.fn(),
  });
  invoke.mockReset();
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
    expect(await screen.findByText("Overlook's core isn't running in this window")).toBeTruthy();
    expect(screen.getByText("npm run tauri dev").tagName).toBe("CODE");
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
