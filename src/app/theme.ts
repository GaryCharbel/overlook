import { useCallback, useEffect, useState } from "react";

export type ThemeChoice = "system" | "dark" | "light";
const KEY = "overlook.theme";

function systemTheme(): "dark" | "light" {
  return window.matchMedia?.("(prefers-color-scheme: light)").matches ? "light" : "dark";
}

function readChoice(): ThemeChoice {
  const v = localStorage.getItem(KEY);
  return v === "dark" || v === "light" || v === "system" ? v : "system";
}

/** Theme choice (kept in the webview's local storage, a UI preference only). */
export function useTheme() {
  const [choice, setChoice] = useState<ThemeChoice>(readChoice);
  const [system, setSystem] = useState(systemTheme);

  useEffect(() => {
    const mq = window.matchMedia?.("(prefers-color-scheme: light)");
    if (!mq) return;
    const onChange = () => setSystem(mq.matches ? "light" : "dark");
    mq.addEventListener("change", onChange);
    return () => mq.removeEventListener("change", onChange);
  }, []);

  const applied = choice === "system" ? system : choice;
  useEffect(() => {
    document.documentElement.dataset.theme = applied;
  }, [applied]);

  const choose = useCallback((next: ThemeChoice) => {
    localStorage.setItem(KEY, next);
    setChoice(next);
  }, []);

  return { choice, applied, choose };
}
