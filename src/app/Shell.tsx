import { useQueryClient } from "@tanstack/react-query";
import { Monitor, Moon, Sun, Wrench, type LucideIcon } from "lucide-react";
import { useEffect, type ReactNode } from "react";
import { Tooltip } from "../ui/components";
import { Logo } from "./Logo";
import { useTheme, type ThemeChoice } from "./theme";

export type Route = "setup";

interface NavItem {
  route: Route;
  label: string;
  icon: LucideIcon;
  shortcut: string;
}

/** Only screens that exist are listed; new ones are added as they land. */
export const NAV: NavItem[] = [
  { route: "setup", label: "Setup", icon: Wrench, shortcut: "Ctrl+1" },
];

const THEMES: { value: ThemeChoice; label: string; icon: LucideIcon }[] = [
  { value: "system", label: "Match Windows", icon: Monitor },
  { value: "dark", label: "Dark", icon: Moon },
  { value: "light", label: "Light", icon: Sun },
];

export function Shell({
  route,
  onNavigate,
  children,
}: {
  route: Route;
  onNavigate: (r: Route) => void;
  children: ReactNode;
}) {
  const { choice, choose } = useTheme();
  const queryClient = useQueryClient();

  useEffect(() => {
    const onKey = (e: KeyboardEvent) => {
      // F5 / Ctrl+R refresh the data instead of reloading the window.
      if (e.key === "F5" || (e.ctrlKey && e.key.toLowerCase() === "r")) {
        e.preventDefault();
        void queryClient.invalidateQueries();
        return;
      }
      if (e.ctrlKey && !e.shiftKey && !e.altKey) {
        const item = NAV[Number(e.key) - 1];
        if (item) {
          e.preventDefault();
          onNavigate(item.route);
        }
      }
    };
    window.addEventListener("keydown", onKey);
    return () => window.removeEventListener("keydown", onKey);
  }, [onNavigate, queryClient]);

  return (
    <div className="app">
      <a className="skip-link" href="#main">
        Skip to content
      </a>
      <nav className="sidebar" aria-label="Main">
        <div className="brand">
          <Logo />
          <span className="brand-name">Overlook</span>
        </div>
        <ul className="nav-list">
          {NAV.map((item) => (
            <li key={item.route}>
              <Tooltip content={`${item.label} (${item.shortcut})`}>
                <button
                  type="button"
                  className="nav-item"
                  aria-current={route === item.route ? "page" : undefined}
                  onClick={() => onNavigate(item.route)}
                >
                  <item.icon aria-hidden size="1.25rem" />
                  <span className="nav-label">{item.label}</span>
                </button>
              </Tooltip>
            </li>
          ))}
        </ul>
        <div className="theme-switch" role="radiogroup" aria-label="Theme">
          {THEMES.map((t) => (
            <Tooltip key={t.value} content={t.label}>
              <button
                type="button"
                role="radio"
                aria-checked={choice === t.value}
                aria-label={t.label}
                className="theme-option"
                onClick={() => choose(t.value)}
              >
                <t.icon aria-hidden size="1.1rem" />
              </button>
            </Tooltip>
          ))}
        </div>
      </nav>
      <main id="main" className="content" tabIndex={-1}>
        <div className="content-inner">{children}</div>
      </main>
    </div>
  );
}
