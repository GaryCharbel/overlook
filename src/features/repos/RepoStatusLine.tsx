import { GitBranch } from "lucide-react";
import type { StatusReading, StatusSummary } from "../../api/status";
import { RichText, StatusChip, Tooltip } from "../../ui/components";

function plural(n: number, one: string, many = `${one}s`) {
  return `${n} ${n === 1 ? one : many}`;
}

function HeadLabel({ status }: { status: StatusSummary }) {
  const head = status.head;
  const text =
    head.kind === "branch"
      ? head.name
      : head.kind === "detached"
        ? `Detached at ${head.oid.slice(0, 7)}`
        : `${head.name} (no commits yet)`;
  return (
    <p className="repo-branch">
      <GitBranch aria-hidden size="1em" />
      <span>{text}</span>
    </p>
  );
}

/** A tag or chip with a hover tooltip and the same words for screen readers.
 * Not focusable: a page of cards shouldn't add dozens of tab stops. */
function Hint({ tip, children }: { tip: string; children: React.ReactNode }) {
  return (
    <Tooltip content={tip}>
      <span className="chip-trigger">
        {children}
        <span className="visually-hidden">: {tip}</span>
      </span>
    </Tooltip>
  );
}

function Changes({ status }: { status: StatusSummary }) {
  const changes = status.changedEntries + status.untrackedItems;
  const parts = [
    status.staged && plural(status.staged, "staged change"),
    status.unstaged && plural(status.unstaged, "unstaged change"),
    status.untrackedItems && plural(status.untrackedItems, "untracked item"),
  ].filter(Boolean);
  return (
    <>
      {status.conflicted > 0 && (
        <StatusChip status="failed" label={plural(status.conflicted, "conflict")} />
      )}
      {changes === 0 && status.conflicted === 0 ? (
        <StatusChip status="ok" label="Clean" />
      ) : changes > 0 ? (
        <Hint tip={parts.join(", ")}>
          <StatusChip status="warning" label={plural(changes, "change")} />
        </Hint>
      ) : null}
    </>
  );
}

function UpstreamTag({ status }: { status: StatusSummary }) {
  const up = status.upstream;
  if (!up) {
    if (status.head.kind !== "branch") return null;
    return (
      <Hint tip="This branch doesn't track a remote branch. Whether it exists on GitHub is shown on the Branches screen (coming next).">
        <span className="tag">No upstream</span>
      </Hint>
    );
  }
  if (up.gone) {
    return (
      <Hint
        tip={`${up.name} no longer exists on the remote (deleted there and pruned here). If this branch was merged, it may be safe to delete.`}
      >
        <StatusChip status="warning" label="Upstream deleted" />
      </Hint>
    );
  }
  if (up.ahead === null || up.behind === null) {
    return (
      <Hint tip={`Tracks ${up.name}; how far ahead or behind isn't known yet.`}>
        <StatusChip status="unknown" label="Unknown vs upstream" />
      </Hint>
    );
  }
  if (up.ahead === 0 && up.behind === 0) {
    return (
      <Hint tip={`Same commits as ${up.name}, as of the last fetch.`}>
        <span className="tag">In sync</span>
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
      <span className="tag" aria-hidden>
        {up.ahead > 0 && `↑${up.ahead}`}
        {up.ahead > 0 && up.behind > 0 && " "}
        {up.behind > 0 && `↓${up.behind}`}
      </span>
    </Hint>
  );
}

/** Branch, changes and upstream for one repository card. */
export function RepoStatusLine({ reading }: { reading: StatusReading | undefined }) {
  if (!reading) {
    return (
      <div className="repo-status" aria-hidden>
        <span className="skeleton skeleton-line" />
      </div>
    );
  }
  if (reading.state === "failed") {
    return (
      <div className="repo-status repo-status-failed">
        <StatusChip status="warning" label="Can't read" />
        <p className="tool-problem">{reading.title}</p>
        <p className="tool-action">
          <RichText text={reading.action} />
        </p>
      </div>
    );
  }
  const s = reading.status;
  return (
    <div className="repo-status">
      <HeadLabel status={s} />
      <div className="repo-chips">
        <Changes status={s} />
        <UpstreamTag status={s} />
        {s.stashes > 0 && (
          <Hint tip="Changes put aside with git stash.">
            <span className="tag">{plural(s.stashes, "stash", "stashes")}</span>
          </Hint>
        )}
        {!s.reliable && (
          <Hint tip="Git printed something Overlook didn't understand, so these counts may be wrong. Run git status in this folder to check.">
            <StatusChip status="unknown" label="Partly unread" />
          </Hint>
        )}
      </div>
    </div>
  );
}
