import type { StatusReading, StatusSummary } from "../../api/status";
import { Mark } from "../../ui/components";
import { Hint, plural } from "../../ui/hint";

/** The branch, or what HEAD is when it isn't on one. */
export function headText(status: StatusSummary) {
  const head = status.head;
  return head.kind === "branch"
    ? head.name
    : head.kind === "detached"
      ? `Detached at ${head.oid.slice(0, 7)}`
      : `${head.name} (no commits yet)`;
}

/** Local changes: conflicts, Clean or N changes, stashes, partly unread. */
export function ChangesCell({ reading }: { reading: StatusReading | undefined }) {
  if (!reading) return <span className="skeleton skeleton-chip" aria-hidden />;
  if (reading.state === "failed") return <Mark status="warning" label="Can't read" />;
  const s = reading.status;
  const changes = s.changedEntries + s.untrackedItems;
  const parts = [
    s.staged && plural(s.staged, "staged change"),
    s.unstaged && plural(s.unstaged, "unstaged change"),
    s.untrackedItems && plural(s.untrackedItems, "untracked item"),
  ].filter(Boolean);
  return (
    <span className="marks">
      {s.conflicted > 0 && <Mark status="failed" label={plural(s.conflicted, "conflict")} />}
      {changes === 0 && s.conflicted === 0 ? (
        <Mark status="ok" label="Clean" />
      ) : changes > 0 ? (
        <Hint tip={parts.join(", ")}>
          <Mark status="warning" label={plural(changes, "change")} />
        </Hint>
      ) : null}
      {s.stashes > 0 && (
        <Hint tip="Changes put aside with git stash.">
          <Mark quiet label={plural(s.stashes, "stash", "stashes")} />
        </Hint>
      )}
      {!s.reliable && (
        <Hint tip="Git printed something Overlook didn't understand, so these counts may be wrong. Run git status in this folder to check.">
          <Mark status="unknown" label="Partly unread" />
        </Hint>
      )}
    </span>
  );
}

/** Where the branch stands against its upstream. */
export function UpstreamCell({ reading }: { reading: StatusReading | undefined }) {
  if (!reading) return <span className="skeleton skeleton-chip" aria-hidden />;
  if (reading.state === "failed") return <Dash />;
  const status = reading.status;
  const up = status.upstream;
  if (!up) {
    if (status.head.kind !== "branch") return <Dash />;
    return (
      <Hint tip="This branch doesn't track a remote branch. Whether it exists on GitHub will be shown on the Branches screen (milestone M3).">
        <Mark quiet label="No upstream" />
      </Hint>
    );
  }
  if (up.gone) {
    return (
      <Hint
        tip={`${up.name} no longer exists on the remote (deleted there and pruned here). If this branch was merged, it may be safe to delete.`}
      >
        <Mark status="warning" label="Upstream deleted" />
      </Hint>
    );
  }
  if (up.ahead === null || up.behind === null) {
    return (
      <Hint tip={`Tracks ${up.name}; how far ahead or behind isn't known yet.`}>
        <Mark status="unknown" label="Unknown vs upstream" />
      </Hint>
    );
  }
  if (up.ahead === 0 && up.behind === 0) {
    return (
      <Hint tip={`Same commits as ${up.name}, as of the last fetch.`}>
        <Mark quiet label="In sync" />
      </Hint>
    );
  }
  const words = [
    up.ahead > 0 && `${plural(up.ahead, "commit")} not on ${up.name} yet`,
    up.behind > 0 && `${plural(up.behind, "commit")} on ${up.name} not here yet`,
  ]
    .filter(Boolean)
    .join("; ");
  return (
    <Hint tip={`${words} (as of the last fetch)`}>
      <span className="mark mark-quiet cell-num" aria-hidden>
        {up.ahead > 0 && `↑${up.ahead}`}
        {up.ahead > 0 && up.behind > 0 && " "}
        {up.behind > 0 && `↓${up.behind}`}
      </span>
    </Hint>
  );
}

/** Nothing to say: a dash on screen, a word for screen readers. */
export function Dash() {
  return (
    <span className="mark mark-quiet">
      <span aria-hidden>—</span>
      <span className="visually-hidden">unknown</span>
    </span>
  );
}
