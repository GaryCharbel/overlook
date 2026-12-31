import { useQueryClient } from "@tanstack/react-query";
import { FolderSearch, GitGraph, RefreshCw, Settings2 } from "lucide-react";
import { memo, useEffect, useMemo, useRef, useState, type KeyboardEvent } from "react";
import { CoreError } from "../../api/core";
import {
  GRAPH_MAX,
  GRAPH_PAGE,
  useRepoGraph,
  type GraphCommit,
  type GraphInfo,
} from "../../api/graph";
import { useRepos } from "../../api/repos";
import {
  Button,
  Card,
  EmptyState,
  ErrorState,
  LoadingRows,
  Mark,
  PageHeader,
  RichText,
  Tooltip,
} from "../../ui/components";
import { plural } from "../../ui/hint";
import { formatClock, formatDay, formatWhen } from "../../ui/time";
import { fetchedText } from "../branches/words";
import { foldWorktrees } from "../repos/fold";
import { incomingLines, LANE, laneX, lanesShown, refView, ROW, rowOfBranch } from "./lanes";

export function GraphScreen({
  repoPath,
  onPickRepo,
  onOpenSetup,
  focusBranch,
}: {
  /** The repository on screen (shared with Branches, remembered). */
  repoPath: string | null;
  onPickRepo: (path: string) => void;
  onOpenSetup: () => void;
  /** A branch to find and highlight (from Branches' "Show in graph"). */
  focusBranch: string | null;
}) {
  const repos = useRepos();
  const client = useQueryClient();
  const folded = useMemo(() => foldWorktrees(repos.data?.repos ?? []), [repos.data]);
  const list = folded.shown;
  const ownerOf = (p: string | null) =>
    [...folded.worktreesOf].find(([, wts]) => wts.some((w) => w.path === p))?.[0];
  const path = list.some((r) => r.path === repoPath)
    ? repoPath
    : (ownerOf(repoPath) ?? list[0]?.path ?? null);
  // Same as Branches: read a newly picked repository after a short pause.
  const [readPath, setReadPath] = useState(path);
  useEffect(() => {
    if (path === readPath) return;
    const t = setTimeout(() => setReadPath(path), readPath === null ? 0 : 300);
    return () => clearTimeout(t);
  }, [path, readPath]);
  const [limit, setLimit] = useState(GRAPH_PAGE);
  // The table is one tab stop: this row takes it, and the arrow keys move
  // it (issue #64). `keyFocus` is true while a row has focus, so its full
  // subject shows.
  const [active, setActive] = useState(0);
  const [keyFocus, setKeyFocus] = useState(false);
  // A different repository starts from the first page (and row) again.
  const [limitFor, setLimitFor] = useState(readPath);
  if (limitFor !== readPath) {
    setLimitFor(readPath);
    setLimit(GRAPH_PAGE);
    setActive(0);
  }
  const graph = useRepoGraph(readPath, limit);
  // The reader returns at most GRAPH_MAX commits: no "Show more" past it.
  // Taken from what was read, not what was asked: while the last page is
  // still loading the button keeps saying "Reading…" (review of PR #68).
  const atCap = limit >= GRAPH_MAX && !graph.isPlaceholderData;
  // When the button gives way to the cap line, keep keyboard focus there.
  const capRef = useRef<HTMLSpanElement>(null);
  useEffect(() => {
    if (atCap && document.activeElement === document.body) capRef.current?.focus();
  }, [atCap]);
  const data: Extract<GraphInfo, { state: "ok" }> | undefined =
    graph.data?.state === "ok" && readPath === path ? graph.data : undefined;
  const commits = useMemo(() => data?.graph.commits ?? [], [data]);
  const incoming = useMemo(() => incomingLines(commits), [commits]);
  const lanes = lanesShown(data?.graph.width ?? 1);
  const gutterUnits = lanes.drawn * LANE + 6;
  const tabRow = Math.max(0, Math.min(active, commits.length - 1));

  const rowOf = (el: EventTarget | null) => {
    const row = el instanceof Element ? el.closest<HTMLElement>("[data-row]") : null;
    return row ? Number(row.dataset.row) : -1;
  };
  const focusRowAt = (i: number) => {
    const row = document.querySelector<HTMLElement>(`.graph-table [data-row="${i}"]`);
    row?.focus();
    row?.scrollIntoView?.({ block: "nearest" });
  };
  const onRowsKey = (e: KeyboardEvent<HTMLTableSectionElement>) => {
    const at = rowOf(e.target);
    if (at < 0 || e.altKey || e.ctrlKey || e.metaKey) return;
    const page = 10;
    const last = commits.length - 1;
    const to =
      e.key === "ArrowDown"
        ? at + 1
        : e.key === "ArrowUp"
          ? at - 1
          : e.key === "PageDown"
            ? at + page
            : e.key === "PageUp"
              ? at - page
              : e.key === "Home"
                ? 0
                : e.key === "End"
                  ? last
                  : null;
    if (to === null) return;
    e.preventDefault();
    focusRowAt(Math.max(0, Math.min(to, last)));
  };

  const refresh = () => {
    if (!readPath || readPath !== path || graph.isFetching) return;
    void client.invalidateQueries({ queryKey: ["graph", readPath] }, { cancelRefetch: false });
  };

  // Find, show and focus the branch asked for from Branches.
  const focusRow = focusBranch ? rowOfBranch(commits, focusBranch) : -1;
  const focused = useRef<string | null>(null);
  useEffect(() => {
    if (focusRow < 0 || !focusBranch) return;
    const key = `${readPath}:${focusBranch}`;
    if (focused.current === key) return;
    // After this render's effects: the app moves focus to a new screen's
    // title when it opens, and the row must win (review of PR #61). Marked
    // done only when it ran, so a cancelled frame (StrictMode) tries again.
    const frame = requestAnimationFrame(() => {
      focused.current = key;
      const row = document.querySelector<HTMLElement>(`[data-row="${focusRow}"]`);
      row?.scrollIntoView?.({ block: "center" });
      row?.focus();
    });
    return () => cancelAnimationFrame(frame);
  }, [focusRow, focusBranch, readPath]);

  let body;
  if (repos.isPending) {
    body = (
      <Card>
        <LoadingRows rows={4} label="Looking for repositories in your folders" />
      </Card>
    );
  } else if (repos.error) {
    body = (
      <Card>
        <ErrorState
          title={repos.error.message}
          action={
            repos.error instanceof CoreError
              ? repos.error.action
              : "Try again. If it keeps failing, restart Overlook."
          }
          onRetry={() => void repos.refetch()}
        />
      </Card>
    );
  } else if (list.length === 0) {
    body = (
      <Card>
        <EmptyState
          icon={FolderSearch}
          title={
            repos.data.folders === 0
              ? "Choose where your repositories are"
              : "No repositories found in your folders"
          }
          action={
            <Button icon={Settings2} onClick={onOpenSetup}>
              {repos.data.folders === 0 ? "Add a folder in Setup" : "Check your folders in Setup"}
            </Button>
          }
        />
      </Card>
    );
  } else if (graph.error && readPath === path) {
    body = (
      <Card>
        <ErrorState
          title={graph.error.message}
          action={
            graph.error instanceof CoreError
              ? graph.error.action
              : "Press Refresh. If it keeps failing, restart Overlook."
          }
          onRetry={refresh}
          retryLabel="Refresh"
        />
      </Card>
    );
  } else if (graph.data?.state === "failed" && readPath === path) {
    body = (
      <Card>
        <ErrorState
          title={graph.data.title}
          action={graph.data.action}
          onRetry={refresh}
          retryLabel="Refresh"
        />
      </Card>
    );
  } else if (!data) {
    body = (
      <Card>
        <LoadingRows rows={8} label="Reading the history" />
      </Card>
    );
  } else if (commits.length === 0) {
    body = (
      <Card>
        <EmptyState icon={GitGraph} title="No commits" />
      </Card>
    );
  } else {
    body = (
      <>
        {data.graph.unparsed > 0 && (
          <div className="notice notice-warning" role="alert">
            <p className="row-note-line">
              <Mark
                status="warning"
                label={`${plural(data.graph.unparsed, "line")} from Git couldn't be read, so some commits may be missing`}
              />{" "}
              Run <code>git log --all</code> in this folder to see them.
            </p>
          </div>
        )}
        {focusBranch && focusRow < 0 && (
          <div className="notice notice-warning" role="status">
            <p className="row-note-line">
              <Mark
                status="unknown"
                label={`${focusBranch} isn't in the newest ${plural(commits.length, "commit")}`}
              />
              {data.graph.more && atCap && (
                <span>
                  <RichText text={`Run \`git log ${focusBranch}\` in this folder to see it.`} />
                </span>
              )}
              {data.graph.more && !atCap && (
                <button
                  type="button"
                  className="link-button"
                  aria-disabled={graph.isFetching}
                  onClick={() => !graph.isFetching && setLimit((l) => l + GRAPH_PAGE)}
                >
                  {graph.isFetching ? "Reading…" : "Show more"}
                </button>
              )}
            </p>
          </div>
        )}
        <div className="card table-card graph-card">
          <table className="graph-table">
            <colgroup>
              {/* The lanes' width, plus room for a "+N" marker. */}
              <col style={{ width: `${gutterUnits / 16 + (lanes.hidden ? 1.6 : 0.5)}rem` }} />
            </colgroup>
            <thead>
              <tr>
                <th scope="col">
                  <span className="visually-hidden">Lines</span>
                </th>
                <th scope="col">Commit</th>
                <th scope="col" className="gr-col-author">
                  Author
                </th>
                <th scope="col" className="gr-col-when">
                  When
                </th>
                <th scope="col" className="gr-col-oid">
                  Commit id
                </th>
              </tr>
            </thead>
            <tbody
              onKeyDown={onRowsKey}
              onFocus={(e) => {
                const at = rowOf(e.target);
                if (at < 0) return;
                setActive(at);
                setKeyFocus(true);
              }}
              onBlur={(e) => {
                if (!e.currentTarget.contains(e.relatedTarget as Node | null)) setKeyFocus(false);
              }}
            >
              {commits.map((c, i) => (
                <CommitRow
                  key={c.oid}
                  c={c}
                  index={i}
                  incoming={incoming[i] ?? NO_LINES}
                  gutterUnits={gutterUnits}
                  drawn={lanes.drawn}
                  hidden={i === 0 ? lanes.hidden : 0}
                  highlight={i === focusRow}
                  tabStop={i === tabRow}
                  showFull={keyFocus && i === tabRow}
                />
              ))}
            </tbody>
          </table>
        </div>
        {data.graph.more && atCap && (
          <div className="graph-more">
            <Tooltip content="Older history isn't drawn here. Run git log in this folder to see it.">
              <span className="mark mark-quiet" tabIndex={0} ref={capRef}>
                Showing the newest {GRAPH_MAX} commits
              </span>
            </Tooltip>
          </div>
        )}
        {data.graph.more && !atCap && (
          <div className="graph-more">
            <Button
              variant="secondary"
              busy={graph.isFetching}
              aria-disabled={graph.isFetching}
              onClick={() => !graph.isFetching && setLimit((l) => l + GRAPH_PAGE)}
            >
              {graph.isFetching ? "Reading…" : `Show ${GRAPH_PAGE} more`}
            </Button>
          </div>
        )}
      </>
    );
  }

  return (
    <>
      <PageHeader
        title="Graph"
        info="The newest commits of one repository across all its branches, on this PC and their GitHub copies, as coloured lines: where work forked and merged. Branch names sit on the commits they point at. It only reads."
        meta={
          data && (
            <>
              <span>
                <strong>{commits.length}</strong> {commits.length === 1 ? "commit" : "commits"},
                newest first
              </span>
              <span className="checked-at">{fetchedText(data.fetched)}</span>
              <span className="checked-at">Read {formatClock(data.readAt)}</span>
            </>
          )
        }
        actions={
          <Button
            icon={RefreshCw}
            busy={graph.isFetching}
            aria-disabled={graph.isFetching}
            onClick={refresh}
          >
            {graph.isFetching ? "Reading…" : "Refresh"}
          </Button>
        }
      />
      {list.length > 0 && (
        <div className="pr-toolbar br-toolbar">
          <label className="br-repo">
            <span className="br-repo-label">Repository</span>
            <select value={path ?? ""} onChange={(e) => onPickRepo(e.target.value)}>
              {list.map((r) => (
                <option key={r.path} value={r.path} title={r.path}>
                  {r.name}
                  {r.kind === "worktree" ? " (worktree)" : ""}
                  {list.filter((o) => o.name === r.name).length > 1 ? ` · ${r.folder}` : ""}
                </option>
              ))}
            </select>
          </label>
        </div>
      )}
      <p className="visually-hidden" role="status" aria-live="polite">
        {data && !graph.isFetching ? plural(commits.length, "commit") : ""}
      </p>
      {body}
    </>
  );
}

const lane = (color: number) => `var(--lane-${((color % 8) + 8) % 8})`;
/** Stable, so rows without incoming lines don't re-render for nothing. */
const NO_LINES: { from: number; to: number; color: number }[] = [];

/** One commit's row; memoised, so a refetch or focus change doesn't redraw
 * thousands of SVGs. */
const CommitRow = memo(function CommitRow({
  c,
  index,
  incoming,
  gutterUnits,
  drawn,
  hidden,
  highlight,
  tabStop,
  showFull,
}: {
  c: GraphCommit;
  index: number;
  incoming: { from: number; to: number; color: number }[];
  gutterUnits: number;
  drawn: number;
  hidden: number;
  highlight: boolean;
  /** This row is the table's one tab stop. */
  tabStop: boolean;
  /** This row has keyboard focus: show its full subject. */
  showFull: boolean;
}) {
  const mid = ROW / 2;
  const visible = (col: number) => col < drawn;
  const x = laneX;
  const headRef = c.refs.find((r) => r.kind === "head");
  return (
    <tr
      data-row={index}
      tabIndex={tabStop ? 0 : -1}
      className={highlight ? "graph-highlight" : undefined}
    >
      <td className="graph-gutter">
        <svg
          viewBox={`0 0 ${gutterUnits} ${ROW}`}
          style={{ width: `${gutterUnits / 16}rem`, height: `${ROW / 16}rem` }}
          aria-hidden
          focusable="false"
        >
          {/* Only halves whose line from the row above was drawn too. */}
          {incoming
            .filter((l) => visible(l.from) && visible(l.to))
            .map((l, k) => (
              <line
                key={`in${k}`}
                x1={x(l.to)}
                y1={0}
                x2={x(l.to)}
                y2={mid}
                stroke={lane(l.color)}
                strokeWidth={2}
              />
            ))}
          {c.lines
            .filter((l) => visible(l.from) && visible(l.to))
            .map((l, k) =>
              l.from === l.to ? (
                <line
                  key={`out${k}`}
                  x1={x(l.from)}
                  y1={mid}
                  x2={x(l.to)}
                  y2={ROW}
                  stroke={lane(l.color)}
                  strokeWidth={2}
                />
              ) : (
                <path
                  key={`out${k}`}
                  d={`M ${x(l.from)} ${mid} C ${x(l.from)} ${ROW}, ${x(l.to)} ${mid}, ${x(l.to)} ${ROW}`}
                  fill="none"
                  stroke={lane(l.color)}
                  strokeWidth={2}
                />
              ),
            )}
          {visible(c.lane) && (
            <circle
              cx={x(c.lane)}
              cy={mid}
              r={c.merge ? 4.5 : 4}
              fill={c.merge ? "var(--surface)" : lane(c.color)}
              stroke={lane(c.color)}
              strokeWidth={c.merge ? 2.5 : 1.5}
            />
          )}
        </svg>
        {hidden > 0 && (
          <span className="graph-more-lanes" title={`${hidden} more lanes not drawn`}>
            +{hidden}
          </span>
        )}
        {!visible(c.lane) && (
          <span className="graph-more-lanes" title="This commit is on a lane not drawn">
            +<span className="visually-hidden"> (on a lane not drawn)</span>
          </span>
        )}
      </td>
      <th scope="row" className="graph-commit">
        <span className="graph-line">
          {headRef && (
            <span
              className="graph-ref graph-ref-head"
              title={
                headRef.name === "HEAD"
                  ? "Detached HEAD: checked out here, not on a branch"
                  : `${headRef.name}: checked out here`
              }
            >
              {headRef.name}
              <span className="visually-hidden">
                {headRef.name === "HEAD" ? " (detached, checked out)" : " (checked out)"}
              </span>
            </span>
          )}
          {c.refs
            .filter((r) => r.kind !== "head")
            .map((r) => {
              const v = refView(r);
              return (
                <span
                  key={`${r.kind}:${r.name}`}
                  className={`graph-ref graph-ref-${r.kind}`}
                  title={r.kind === "tag" ? `tag ${v.text}` : v.text}
                >
                  {r.kind === "tag" ? `tag ${v.text}` : v.text}
                </span>
              );
            })}
          {showFull ? (
            <Tooltip
              open
              content={
                <>
                  {c.refs.length > 0 && (
                    <span className="graph-tip-refs">
                      {c.refs
                        .map((r) =>
                          r.kind === "head"
                            ? `${r.name} (checked out)`
                            : r.kind === "tag"
                              ? `tag ${refView(r).text}`
                              : refView(r).text,
                        )
                        .join(" · ")}
                    </span>
                  )}
                  {c.subject || "(no message)"}
                </>
              }
            >
              <span className="graph-subject">{c.subject || "(no message)"}</span>
            </Tooltip>
          ) : (
            <span className="graph-subject" title={c.subject}>
              {c.subject || "(no message)"}
            </span>
          )}
          {c.merge && <span className="visually-hidden"> (merge)</span>}
        </span>
      </th>
      <td className="gr-col-author graph-muted">{c.author}</td>
      <td className="gr-col-when graph-muted">
        {c.at !== null ? (
          <span title={formatWhen(c.at)}>{formatDay(c.at)}</span>
        ) : (
          <Mark status="unknown" label="Unknown" />
        )}
      </td>
      <td className="gr-col-oid graph-oid">{c.oid.slice(0, 7)}</td>
    </tr>
  );
});
