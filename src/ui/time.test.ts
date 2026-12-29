import { describe, expect, it } from "vitest";
import { formatWhen } from "./time";

describe("formatWhen", () => {
  it("shows only the time for today, and the day as well otherwise", () => {
    const now = new Date(2026, 11, 29, 15, 0);
    const today = new Date(2026, 11, 29, 10, 5).getTime() / 1000;
    const yesterday = new Date(2026, 11, 28, 10, 5).getTime() / 1000;
    expect(formatWhen(today, now)).not.toMatch(/28|Dec/);
    expect(formatWhen(yesterday, now)).toMatch(/28/);
  });
});
