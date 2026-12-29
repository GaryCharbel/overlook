import { focusManager } from "@tanstack/react-query";

/** Makes React Query treat the app as focused only while the Overlook window
 * has focus (by default it only watches whether the page is visible, so
 * alt-tabbing away from a visible window wouldn't count). Called once at
 * start-up; returns the clean-up. */
export function followWindowFocus() {
  focusManager.setEventListener((setFocused) => {
    const on = () => setFocused(true);
    const off = () => setFocused(false);
    window.addEventListener("focus", on);
    window.addEventListener("blur", off);
    setFocused(document.hasFocus());
    return () => {
      window.removeEventListener("focus", on);
      window.removeEventListener("blur", off);
    };
  });
}
