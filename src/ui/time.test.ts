import { describe, expect, it } from "vitest";
import { formatDay, formatWhen } from "./time";

describe("formatWhen", () => {
  it("shows only the time for today, and the day as well otherwise", () => {
    const now = new Date(2026, 11, 29, 15, 0);
    const today = new Date(2026, 11, 29, 10, 5).getTime() / 1000;
    const yesterday = new Date(2026, 11, 28, 10, 5).getTime() / 1000;
    expect(formatWhen(today, now)).not.toMatch(/28|Dec/);
    expect(formatWhen(yesterday, now)).toMatch(/28/);
    expect(formatWhen(yesterday, now)).not.toMatch(/2026/);
    // Another year shows the year, so an old branch doesn't look recent.
    const old = new Date(2024, 2, 4, 10, 0).getTime() / 1000;
    expect(formatWhen(old, now)).toMatch(/2024/);
  });
});

describe("formatDay", () => {
  it("says today, the day, or the day and year", () => {
    const now = new Date(2026, 11, 29, 15, 0);
    expect(formatDay(new Date(2026, 11, 29, 9, 0).getTime() / 1000, now)).toBe("Today");
    expect(formatDay(new Date(2026, 5, 3).getTime() / 1000, now)).not.toMatch(/2026|:/);
    expect(formatDay(new Date(2024, 2, 4).getTime() / 1000, now)).toMatch(/2024/);
  });
});
