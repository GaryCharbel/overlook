// @vitest-environment jsdom
import { act, renderHook } from "@testing-library/react";
import { describe, expect, it } from "vitest";
import { useWindowFocused } from "./focus";

describe("useWindowFocused", () => {
  it("follows the window's focus and blur", () => {
    const { result } = renderHook(() => useWindowFocused());
    act(() => {
      window.dispatchEvent(new Event("blur"));
    });
    expect(result.current).toBe(false);
    act(() => {
      window.dispatchEvent(new Event("focus"));
    });
    expect(result.current).toBe(true);
  });
});
