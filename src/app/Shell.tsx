import { useQueryClient } from "@tanstack/react-query";
import {
  FolderGit2,
  GitBranch,
  GitGraph,
  GitPullRequest,
  Monitor,
  Moon,
  PanelLeftClose,
  PanelLeftOpen,
  Sun,
  Wrench,
  type LucideIcon,
} from "lucide-react";
import { useEffect, useState, type ReactNode } from "react";
import { Tooltip } from "../ui/components";
import { Logo } from "./Logo";
import { useTheme, type ThemeChoice } from "./theme";

export type Route = "repos" | "pulls" | "branches" | "graph" | "setup";

interface NavItem {
  route: Route;
  label: string;
  icon: LucideIcon;
  shortcut: string;
}

/** Only screens that exist are listed; new ones are added as they land. */
export const NAV: NavItem[] = [
  { route: "repos", label: "Repositories", icon: FolderGit2, shortcut: "Ctrl+1" },
  { route: "pulls", label: "Pull requests", icon: GitPullRequest, shortcut: "Ctrl+2" },
  { route: "branches", label: "Branches", icon: GitBranch, shortcut: "Ctrl+3" },
  { route: "graph", label: "Graph", icon: GitGraph, shortcut: "Ctrl+4" },
  { route: "setup", label: "Setup", icon: Wrench, shortcut: "Ctrl+5" },
];

const SIDEBAR_KEY = "overlook.sidebar";

/** Whether the sidebar is folded to an icon rail; remembered between runs. */
function useSidebarFolded() {
  const [folded, setFolded] = useState(() => {
    try {
      return localStorage.getItem(SIDEBAR_KEY) === "rail";
    } catch {
      return false;
    }
  });
  const toggle = () =>
    setFolded((f) => {
      try {
        localStorage.setItem(SIDEBAR_KEY, f ? "open" : "rail");
      } catch {
        // Not remembered; it still folds for this run.
      }
      return !f;
    });
  return [folded, toggle] as const;
}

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
  const [folded, toggleFolded] = useSidebarFolded();
  const queryClient = useQueryClient();

  useEffect(() => {
    const onKey = (e: KeyboardEvent) => {
      if (e.repeat) return;
      // F5 / Ctrl+R refresh the data instead of reloading the window.
      if (e.key === "F5" || (e.ctrlKey && e.key.toLowerCase() === "r")) {
        e.preventDefault();
        // Reads already under way finish instead of starting again, so
        // holding or repeating F5 can't stack up git and gh processes.
        // Queries marked keepOnRefresh (the GitHub login) are left alone.
        void queryClient.invalidateQueries(
          { predicate: (q) => !q.meta?.keepOnRefresh },
          { cancelRefetch: false },
        );
        return;
      }
      // Leave Ctrl+digit to text fields (search boxes come later).
      const t = e.target as HTMLElement | null;
      const editing =
        !!t && (t.isContentEditable || ["INPUT", "TEXTAREA", "SELECT"].includes(t.tagName));
      if (!editing && e.ctrlKey && !e.shiftKey && !e.altKey) {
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
    <div className="app" data-sidebar={folded ? "rail" : "open"}>
      <a className="skip-link" href="#main">
        Skip to content
      </a>
      <aside className="sidebar">
        <div className="brand">
          <Logo />
          <span className="brand-name">Overlook</span>
        </div>
        <nav aria-label="Main">
          <ul className="nav-list">
            {NAV.map((item) => (
              <li key={item.route}>
                <Tooltip content={`${item.label} (${item.shortcut})`}>
                  <button
                    type="button"
                    className="nav-item"
                    aria-current={route === item.route ? "page" : undefined}
                    aria-keyshortcuts={item.shortcut.replace("Ctrl", "Control")}
                    onClick={() => onNavigate(item.route)}
                  >
                    <item.icon aria-hidden size="1.25rem" />
                    <span className="nav-label">{item.label}</span>
                  </button>
                </Tooltip>
              </li>
            ))}
          </ul>
        </nav>
        <Tooltip content={folded ? "Show the sidebar labels" : "Fold the sidebar"}>
          <button
            type="button"
            className="nav-item sidebar-toggle"
            aria-label="Collapse sidebar"
            aria-pressed={folded}
            onClick={toggleFolded}
          >
            {folded ? (
              <PanelLeftOpen aria-hidden size="1.25rem" />
            ) : (
              <PanelLeftClose aria-hidden size="1.25rem" />
            )}
            <span className="nav-label">{folded ? "Expand" : "Collapse"}</span>
          </button>
        </Tooltip>
        <div className="theme-switch" role="group" aria-label="Theme">
          {THEMES.map((t) => (
            <Tooltip key={t.value} content={t.label}>
              <button
                type="button"
                aria-pressed={choice === t.value}
                aria-label={t.label}
                className="theme-option"
                onClick={() => choose(t.value)}
              >
                <t.icon aria-hidden size="1.1rem" />
              </button>
            </Tooltip>
          ))}
        </div>
      </aside>
      <main id="main" className="content" tabIndex={-1}>
        <div className="content-inner">{children}</div>
      </main>
    </div>
  );
}
