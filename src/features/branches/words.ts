import type { Branch, Bases, Fetched, Merged, VsGithub } from "../../api/branches";
import type { Status } from "../../ui/components";
import { formatWhen } from "../../ui/time";

/** A label for a table cell: text, optional tooltip, and its status (none =
 * a quiet fact). Status is never colour alone: the screen adds an icon. */
export interface Label {
  text: string;
  tip?: string;
  status?: Status;
}

/** How old the GitHub copies (`origin/…`) are, for a screen's header
 * (Branches and Graph). */
export function fetchedText(f: Fetched): string {
  return f.kind === "at"
    ? `GitHub as of ${formatWhen(f.at)}`
    : f.kind === "never"
      ? "Never fetched"
      : "Last fetch unknown";
}

const folderName = (path: string) =>
  path
    .replace(/[\\/]+$/, "")
    .split(/[\\/]/)
    .pop() ?? path;

/** Where the branch lives, and for local ones how it compares with GitHub. */
export function placeLabel(b: Branch, githubKnown: boolean): Label {
  if (b.place === "github") {
    return { text: "GitHub only", tip: "On GitHub (as of the last fetch), not on this PC." };
  }
  if (b.place === "local") {
    if (b.vsGithub?.kind === "gone") {
      return {
        text: "This PC only",
        tip: "Its GitHub branch was deleted (and pruned here). If it was merged, it may be safe to delete.",
        status: "warning",
      };
    }
    return githubKnown
      ? { text: "This PC only", tip: "Not on GitHub (as of the last fetch)." }
      : {
          text: "This PC",
          tip: "No GitHub branches are known for this repository (no origin, or never fetched), so whether it's on GitHub can't be told.",
          status: "unknown",
        };
  }
  return { text: "Both", ...vsGithubLabel(b.vsGithub) };
}

function vsGithubLabel(v: VsGithub | null): { tip: string; status?: Status } {
  if (!v || v.kind === "notTracking") {
    return {
      tip: "On this PC and GitHub, but this PC's copy doesn't track GitHub's, so whether they hold the same commits isn't known. Push it with `git push -u` to track it.",
      status: "unknown",
    };
  }
  if (v.kind === "unknown") {
    return {
      tip: "How this PC's copy compares with GitHub's couldn't be read.",
      status: "unknown",
    };
  }
  if (v.kind === "gone") return { tip: "Its tracked GitHub branch is gone." };
  const parts = [
    v.ahead > 0 && `${v.ahead} commit${v.ahead === 1 ? "" : "s"} not pushed`,
    v.behind > 0 && `${v.behind} commit${v.behind === 1 ? "" : "s"} on GitHub not pulled`,
  ].filter(Boolean);
  return parts.length === 0
    ? { tip: "Same commits on this PC and GitHub (as of the last fetch)." }
    : { tip: `${parts.join("; ")} (as of the last fetch).`, status: "warning" };
}

/** ↑ not pushed / ↓ not pulled, next to "Both". */
export function syncArrows(b: Branch): string {
  const v = b.vsGithub;
  if (b.place !== "both" || v?.kind !== "tracking") return "";
  return [v.ahead > 0 && `↑${v.ahead}`, v.behind > 0 && `↓${v.behind}`].filter(Boolean).join(" ");
}

/** Merged into the working branch, in words. */
export function mergedLabel(m: Merged, bases: Bases): Label {
  const into = bases.workingName;
  switch (m.kind) {
    case "base":
      return {
        text: "Base branch",
        tip:
          bases.workingRef === bases.mainRef
            ? `The branch others are compared with (${into}).`
            : `One of the branches others are compared with (${into} and ${bases.mainName}).`,
      };
    case "noCommitsOfItsOwn":
      return {
        text: "No commits of its own",
        tip: `At the same commit as ${into}: nothing to merge (a branch just created, for example).`,
      };
    case "byAncestry":
      return { text: "Merged", tip: `Every commit is in ${into}.`, status: "ok" };
    case "byPullRequest":
      return {
        text: `Merged (PR #${m.number})`,
        tip: `Pull request #${m.number} was merged with exactly this branch's last commit (a squash or rebase merge, which Git alone can't see).`,
        status: "ok",
      };
    case "pullRequestDiffers":
      return {
        text: `Changed since PR #${m.number}`,
        tip: `Pull request #${m.number} from this branch was merged, but the branch isn't at that commit now: it changed since, or one copy is out of date. Check it before deleting.`,
        status: "warning",
      };
    case "no":
      return { text: "Not merged", tip: `Has commits ${into} doesn't.` };
    case "unknown":
      return {
        text: "Unknown",
        tip: `Git couldn't compare it with ${into}.`,
        status: "unknown",
      };
  }
}

/** Whether every commit reached main; null = nothing to show. */
export function mainLabel(b: Branch, bases: Bases): Label | null {
  if (b.merged.kind === "base" || bases.workingRef === bases.mainRef) return null;
  if (b.reachedMain === true) return { text: "On main", status: "ok" };
  if (b.reachedMain === false) return { text: "Not on main" };
  return {
    text: "—",
    ...(b.merged.kind === "byPullRequest" || b.merged.kind === "pullRequestDiffers"
      ? {
          tip: "Merged by a pull request, so whether its work reached main can't be told from Git.",
        }
      : { tip: `Git couldn't compare it with ${bases.mainName}.`, status: "unknown" as const }),
  };
}

/** Ahead/behind the working branch: "↑3 ↓1". */
export function vsWorkingText(b: Branch): string {
  const v = b.vsWorking;
  if (!v) return "";
  if (v.ahead === 0 && v.behind === 0) return "even";
  return [v.ahead > 0 && `↑${v.ahead}`, v.behind > 0 && `↓${v.behind}`].filter(Boolean).join(" ");
}

/** Where it's checked out, if not here. */
export function worktreeLabel(b: Branch): Label | null {
  if (!b.worktree) return null;
  if (b.worktreeMissing) {
    return {
      text: `${folderName(b.worktree)} (missing)`,
      tip: `Checked out in ${b.worktree}, but that folder no longer exists. Run \`git worktree prune\` in this repository to tidy it.`,
      status: "warning",
    };
  }
  return {
    text: `open in ${folderName(b.worktree)}`,
    tip: `Checked out in the worktree ${b.worktree}.`,
  };
}

export type PlaceFilter = "all" | "local" | "github" | "both";
export type SortKey = "name" | "updated" | "ahead";

export interface Filters {
  query: string;
  place: PlaceFilter;
  notMerged: boolean;
  inWorktree: boolean;
}

/** Done with: merged in any way, or nothing of its own. */
export function isDone(m: Merged) {
  return (
    m.kind === "byAncestry" ||
    m.kind === "byPullRequest" ||
    m.kind === "noCommitsOfItsOwn" ||
    m.kind === "base"
  );
}

export function filterBranches(branches: Branch[], f: Filters): Branch[] {
  const words = f.query.trim().toLowerCase().split(/\s+/).filter(Boolean);
  return branches.filter((b) => {
    if (f.place !== "all" && b.place !== f.place) return false;
    if (f.notMerged && isDone(b.merged)) return false;
    if (f.inWorktree && !b.worktree) return false;
    const hay = `${b.name}\n${b.lastCommit.subject}\n${b.lastCommit.author}`.toLowerCase();
    return words.every((w) => hay.includes(w));
  });
}

/** Sorted copy. Updated: newest first; ahead: most ahead first; name: A–Z.
 * Unknown values go last. `dir` flips it. */
export function sortBranches(branches: Branch[], key: SortKey, dir: "asc" | "desc"): Branch[] {
  const sign = dir === "asc" ? 1 : -1;
  const value = (b: Branch): number | string | null =>
    key === "name"
      ? b.name.toLowerCase()
      : key === "updated"
        ? b.lastCommit.at
        : (b.vsWorking?.ahead ?? null);
  return [...branches].sort((a, b) => {
    const va = value(a);
    const vb = value(b);
    if (va === null && vb === null) return a.name.localeCompare(b.name);
    if (va === null) return 1;
    if (vb === null) return -1;
    const c =
      typeof va === "string" ? va.localeCompare(vb as string) : (va as number) - (vb as number);
    return c !== 0 ? c * sign : a.name.localeCompare(b.name);
  });
}
