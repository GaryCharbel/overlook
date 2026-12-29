// @vitest-environment jsdom
import { focusManager } from "@tanstack/react-query";
import { describe, expect, it } from "vitest";
import { followWindowFocus } from "./focus";

describe("followWindowFocus", () => {
  it("makes React Query follow the window's focus and blur", () => {
    followWindowFocus();
    window.dispatchEvent(new Event("blur"));
    expect(focusManager.isFocused()).toBe(false);
    window.dispatchEvent(new Event("focus"));
    expect(focusManager.isFocused()).toBe(true);
  });
});
