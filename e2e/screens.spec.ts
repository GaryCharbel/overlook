import { expect, test, type Page } from "@playwright/test";

// Sample data only: never real repositories or accounts.
const ALL_GOOD = {
  git: { state: "ok", label: "Git 2.51.1" },
  gh: { state: "ok", label: "GitHub CLI 2.92.0" },
  signIn: { state: "ok", label: "Signed in as octo-sample" },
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

async function open(page: Page, reply: Reply, opts: { theme?: string; text?: string } = {}) {
  await page.addInitScript(
    ({ reply, theme }) => {
      localStorage.setItem("overlook.theme", theme);
      (window as unknown as Record<string, unknown>).__TAURI_INTERNALS__ = {
        invoke: () =>
          reply === "never"
            ? new Promise(() => {})
            : "ok" in reply
              ? Promise.resolve(reply.ok)
              : Promise.reject(reply.err),
        transformCallback: () => 0,
      };
    },
    { reply, theme: opts.theme ?? "dark" },
  );
  await page.goto("/");
  if (opts.text) {
    await page.addStyleTag({ content: `html { font-size: ${opts.text}; }` });
    // Let layout settle after the root font size changes.
    await page.evaluate(
      () => new Promise((r) => requestAnimationFrame(() => requestAnimationFrame(r))),
    );
  }
}

async function expectNoOverflow(page: Page) {
  const overflow = await page.evaluate(() => {
    const els = [document.documentElement, ...document.querySelectorAll<HTMLElement>("*")];
    return els
      .filter(
        (el) => el.scrollWidth > el.clientWidth + 1 && getComputedStyle(el).overflowX !== "hidden",
      )
      .map((el) => `${el.tagName}.${el.className}`)
      .slice(0, 5);
  });
  expect(overflow, "elements with horizontal overflow").toEqual([]);
}

const shot = (name: string) => ({ path: `e2e/screens/${name}.png` });

test("setup: all working, dark", async ({ page }) => {
  await open(page, { ok: ALL_GOOD });
  await expect(page.getByText("Signed in as octo-sample")).toBeVisible();
  await expectNoOverflow(page);
  await page.screenshot(shot("setup-dark"));
});

test("setup: all working, light", async ({ page }) => {
  await open(page, { ok: ALL_GOOD }, { theme: "light" });
  await expect(page.getByText("Signed in as octo-sample")).toBeVisible();
  await expectNoOverflow(page);
  await page.screenshot(shot("setup-light"));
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
  await expect(page.getByRole("status")).toBeAttached();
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
  for (let i = 0; i < 12; i++) {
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
