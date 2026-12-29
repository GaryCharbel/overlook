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

function Changes({ status }: { status: StatusSummary }) {
  const changes = status.staged + status.unstaged + status.untrackedItems;
  const parts = [
    status.staged && plural(status.staged, "staged change"),
    status.unstaged && plural(status.unstaged, "modified file"),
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
        <Tooltip content={parts.join(", ")}>
          <span tabIndex={0} className="chip-trigger">
            <StatusChip status="warning" label={plural(changes, "change")} />
          </span>
        </Tooltip>
      ) : null}
    </>
  );
}

function UpstreamTag({ status }: { status: StatusSummary }) {
  const up = status.upstream;
  if (!up) {
    if (status.head.kind !== "branch") return null;
    return (
      <Tooltip content="This branch doesn't track a branch on GitHub: as far as git knows, it exists only on this PC.">
        <span className="tag" tabIndex={0}>
          Only on this PC
        </span>
      </Tooltip>
    );
  }
  if (up.gone) {
    return (
      <Tooltip
        content={`${up.name} no longer exists: it was deleted on GitHub (and pruned here). Merged? Then this branch may be safe to delete.`}
      >
        <span tabIndex={0} className="chip-trigger">
          <StatusChip status="warning" label="Upstream deleted" />
        </span>
      </Tooltip>
    );
  }
  if (up.ahead === null || up.behind === null) {
    return (
      <Tooltip content={`Tracks ${up.name}; how far ahead or behind isn't known yet.`}>
        <span tabIndex={0} className="chip-trigger">
          <StatusChip status="unknown" label="Unknown vs upstream" />
        </span>
      </Tooltip>
    );
  }
  if (up.ahead === 0 && up.behind === 0) {
    return (
      <Tooltip content={`Same commits as ${up.name}, as of the last fetch.`}>
        <span className="tag" tabIndex={0}>
          Up to date
        </span>
      </Tooltip>
    );
  }
  const words = [
    up.ahead > 0 && `${plural(up.ahead, "commit")} not on ${up.name} yet`,
    up.behind > 0 && `${plural(up.behind, "commit")} on ${up.name} not here yet`,
  ]
    .filter(Boolean)
    .join("; ");
  return (
    <Tooltip content={`${words} (as of the last fetch).`}>
      <span className="tag" tabIndex={0} aria-label={words}>
        {up.ahead > 0 && `↑${up.ahead}`}
        {up.ahead > 0 && up.behind > 0 && " "}
        {up.behind > 0 && `↓${up.behind}`}
      </span>
    </Tooltip>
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
          <Tooltip content="Changes put aside with git stash.">
            <span className="tag" tabIndex={0}>
              {plural(s.stashes, "stash", "stashes")}
            </span>
          </Tooltip>
        )}
        {!s.reliable && (
          <Tooltip content="Git printed something Overlook didn't understand, so these counts may be wrong. Run `git status` in this folder to check.">
            <span tabIndex={0} className="chip-trigger">
              <StatusChip status="unknown" label="Partly unread" />
            </span>
          </Tooltip>
        )}
      </div>
    </div>
  );
}
