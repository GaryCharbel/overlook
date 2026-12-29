import type { Blocker, PullRequest, Unclear } from "../../api/github";
import type { Status } from "../../ui/components";

/** One reason in plain words: a short line, a tooltip with more, and how
 * serious it is (drives the icon and colour; never colour alone). */
export interface Reason {
  text: string;
  tip: string;
  status: Status;
}

/** What one blocker means, for this pull request. */
export function blockerReason(b: Blocker, pr: PullRequest): Reason {
  const base = pr.base || "its base branch";
  switch (b.kind) {
    case "draft":
      return {
        text: "Draft",
        tip: "Marked as a draft. Mark it ready for review on GitHub when it's done.",
        status: "unknown",
      };
    case "conflicts":
      return {
        text: `Conflicts with ${base}`,
        tip: `Its changes conflict with ${base}. Merge or rebase ${base} into ${pr.head || "the branch"} and resolve the conflicts.`,
        status: "failed",
      };
    case "checksFailing": {
      const n = pr.checks.failed;
      const names = pr.checks.failedNames;
      // Names are capped and repeats dropped, so the count says how many
      // failed whenever it's more than the names shown.
      // Two names in the row; every name Overlook has in the tooltip.
      const shown = names.slice(0, 2);
      return {
        text:
          names.length === 0
            ? `${n} ${n === 1 ? "check" : "checks"} failing`
            : n > shown.length
              ? `${n} failing: ${shown.join(", ")}…`
              : `Failing: ${shown.join(", ")}`,
        tip: `${names.length > 0 ? `Failed: ${names.join(", ")}${n > names.length ? " and more" : ""}. ` : ""}Open the pull request to see the details, fix it and push again.`,
        status: "failed",
      };
    }
    case "changesRequested":
      return {
        text: "Changes requested",
        tip: "A reviewer asked for changes. Address them and ask for another review.",
        status: "failed",
      };
    case "reviewRequired":
      return {
        text: "Needs an approving review",
        tip: "The repository requires an approving review before merging. Ask a reviewer to approve it.",
        status: "warning",
      };
    case "behindBase":
      return {
        text: `Behind ${base}`,
        tip: `The repository requires it to be up to date with ${base}. Update the branch on GitHub, or merge ${base} into it.`,
        status: "warning",
      };
    case "checksRunning": {
      const n = pr.checks.running;
      return {
        text: `${n} ${n === 1 ? "check" : "checks"} still running`,
        tip: "Checks haven't finished. Overlook looks again every 5 minutes, or press Refresh.",
        status: "running",
      };
    }
    case "blockedByRules":
      return {
        text: "Blocked by the repository's rules",
        tip: "GitHub says it can't be merged yet, and nothing above explains why. Most often a required check hasn't reported yet; otherwise a rule such as signed commits or resolved conversations.",
        status: "warning",
      };
  }
}

const FIELD: Record<Extract<Unclear, { kind: "unrecognised" }>["field"], string> = {
  mergeable: "whether it can merge",
  mergeState: "its merge state",
  reviewDecision: "its review decision",
};

/** What Overlook couldn't tell, in plain words. Never shown as fine. */
export function unclearReason(u: Unclear): Reason {
  switch (u.kind) {
    case "stillChecking":
      return {
        text: "GitHub is still checking",
        tip: "GitHub hasn't finished working out whether it can merge. Press Refresh in a moment.",
        status: "unknown",
      };
    case "checksUnknown":
      return {
        text: "Some checks unknown",
        tip: "Some checks are in a state Overlook doesn't recognise. Open the pull request to see them.",
        status: "unknown",
      };
    case "checksNotListed":
      return {
        text: "A check isn't passing",
        tip: "GitHub says a check isn't passing, but it isn't in the list Overlook received. Open the pull request to see it.",
        status: "unknown",
      };
    case "unrecognised":
      return {
        text: `Unrecognised ${FIELD[u.field]}`,
        tip: `GitHub reported ${FIELD[u.field]} as "${u.value}", which Overlook doesn't recognise. Open the pull request to see it; updating Overlook may help.`,
        status: "unknown",
      };
  }
}

/** Everything to say about one pull request, most pressing first. Known
 * blockers come before what couldn't be told. */
export function reasons(pr: PullRequest): Reason[] {
  return [
    ...pr.blockers.map((b) => blockerReason(b, pr)),
    ...pr.unclear.map((u) => unclearReason(u)),
  ];
}

/** The checks in one short label, worst first. */
export function checksLabel(c: PullRequest["checks"]): { text: string; status: Status } | null {
  const total = c.passed + c.failed + c.running + c.unknown;
  if (total === 0) return null;
  if (c.failed > 0) return { text: `${c.failed} of ${total} checks failed`, status: "failed" };
  if (c.running > 0) return { text: `${c.running} of ${total} checks running`, status: "running" };
  if (c.unknown > 0) return { text: `${c.unknown} of ${total} checks unknown`, status: "unknown" };
  return { text: total === 1 ? "Check passed" : `All ${total} checks passed`, status: "ok" };
}

/** Matches a search against what a row shows. */
export function matches(pr: PullRequest, repo: string, query: string): boolean {
  const q = query.trim().toLowerCase();
  if (!q) return true;
  const hay = [pr.title, repo, pr.head, pr.base, pr.author, `#${pr.number}`]
    .join("\n")
    .toLowerCase();
  return q.split(/\s+/).every((word) => hay.includes(word));
}

/** Your own pull request? Logins compare without letter case. */
export function isMine(pr: PullRequest, login: string | null | undefined): boolean {
  return !!login && pr.author.toLowerCase() === login.toLowerCase();
}
