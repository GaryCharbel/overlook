import { useMutation, useQueryClient } from "@tanstack/react-query";
import {
  CloudDownload,
  FolderSearch,
  GitBranch,
  GitGraph,
  RefreshCw,
  Search,
  Settings2,
} from "lucide-react";
import { useEffect, useMemo, useState } from "react";
import {
  branchesKey,
  fetchRepo,
  setWorkingBranch,
  useRepoBranches,
  type Branch,
  type BranchesInfo,
} from "../../api/branches";
import { CoreError } from "../../api/core";
import { useRepos } from "../../api/repos";
import { foldWorktrees } from "../repos/fold";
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
import { Hint, plural } from "../../ui/hint";
import { formatDay, formatWhen } from "../../ui/time";
import {
  filterBranches,
  mainLabel,
  mergedLabel,
  placeLabel,
  sortBranches,
  syncArrows,
  vsWorkingText,
  worktreeLabel,
  type Label,
  type PlaceFilter,
  type SortKey,
} from "./words";

const PLACES: { value: PlaceFilter; label: string }[] = [
  { value: "all", label: "All" },
  { value: "local", label: "This PC only" },
  { value: "github", label: "GitHub only" },
  { value: "both", label: "Both" },
];

/** A label as an inline mark, with its tooltip when it has one. */
function Cell({ label }: { label: Label }) {
  const mark = <Mark status={label.status} quiet={!label.status} label={label.text} />;
  return label.tip ? <Hint tip={label.tip}>{mark}</Hint> : mark;
}

export function BranchesScreen({
  repoPath,
  onPickRepo,
  onOpenSetup,
  onShowInGraph,
}: {
  /** The repository on screen (remembered by the app). */
  repoPath: string | null;
  onPickRepo: (path: string) => void;
  onOpenSetup: () => void;
  /** Opens the Graph screen at this branch. */
  onShowInGraph?: (branch: string) => void;
}) {
  const repos = useRepos();
  const client = useQueryClient();
  // A worktree shares its repository's branches: only repositories (and
  // worktrees whose repository isn't listed) are offered.
  const folded = useMemo(() => foldWorktrees(repos.data?.repos ?? []), [repos.data]);
  const list = folded.shown;
  // The remembered repository, or the first one when it's gone.
  // A remembered worktree that now folds into its repository shows that
  // repository; a repository that's gone falls back to the first one.
  const ownerOf = (p: string | null) =>
    [...folded.worktreesOf].find(([, wts]) => wts.some((w) => w.path === p))?.[0];
  const path = list.some((r) => r.path === repoPath)
    ? repoPath
    : (ownerOf(repoPath) ?? list[0]?.path ?? null);
  // Read a newly picked repository after a short pause, so arrowing through
  // the picker doesn't queue one full read per repository passed.
  const [readPath, setReadPath] = useState(path);
  useEffect(() => {
    if (path === readPath) return;
    const t = setTimeout(() => setReadPath(path), readPath === null ? 0 : 300);
    return () => clearTimeout(t);
  }, [path, readPath]);
  const branches = useRepoBranches(readPath);
  const [query, setQuery] = useState("");
  const [place, setPlace] = useState<PlaceFilter>("all");
  const [notMerged, setNotMerged] = useState(false);
  const [inWorktree, setInWorktree] = useState(false);
  const [sort, setSort] = useState<{ key: SortKey; dir: "asc" | "desc" }>({
    key: "updated",
    dir: "desc",
  });

  // Nothing from the previous repository while a new pick is pending.
  const data: Extract<BranchesInfo, { state: "ok" }> | undefined =
    branches.data?.state === "ok" && readPath === path ? branches.data : undefined;
  const shown = useMemo(() => {
    if (!data) return [];
    const filtered = filterBranches(data.list.branches, { query, place, notMerged, inWorktree });
    return sortBranches(filtered, sort.key, sort.dir);
  }, [data, query, place, notMerged, inWorktree, sort]);
  const filtering = query.trim() !== "" || place !== "all" || notMerged || inWorktree;
  const clearFilters = () => {
    setQuery("");
    setPlace("all");
    setNotMerged(false);
    setInWorktree(false);
  };
  const refresh = () => {
    // A read already under way isn't started again.
    if (!readPath || readPath !== path || branches.isFetching) return;
    void client.invalidateQueries({ queryKey: branchesKey(readPath) }, { cancelRefetch: false });
  };
  // Fetch: the only action that updates anything (GitHub's branches as
  // remote-tracking refs). Afterwards every reading of the repository is
  // refreshed: its branches, its commit graph (every page size), and the
  // status shown on Repositories.
  const fetch = useMutation({
    mutationFn: (p: string) => fetchRepo(p),
    onSettled: (_data, _error, p) => {
      void client.invalidateQueries({ queryKey: branchesKey(p) });
      void client.invalidateQueries({ queryKey: ["graph", p] });
      void client.invalidateQueries({ queryKey: ["status"] });
    },
  });
  // Only for the repository on screen.
  const fetchProblem =
    fetch.variables !== readPath
      ? null
      : fetch.data?.state === "failed"
        ? fetch.data
        : fetch.error
          ? {
              title: fetch.error.message,
              action:
                fetch.error instanceof CoreError
                  ? fetch.error.action
                  : "Press Fetch again. If it keeps failing, restart Overlook.",
            }
          : null;
  // Busy only for the repository being fetched (the backend runs one fetch
  // at a time anyway).
  // One fetch at a time, wherever it was started; the button says which
  // repository is being fetched, so no result is lost by switching.
  const fetchingHere = fetch.isPending && fetch.variables === readPath;
  const fetchingName = fetch.isPending
    ? (list.find((r) => r.path === fetch.variables)?.name ?? "another repository")
    : null;
  const startFetch = () => {
    if (!readPath || readPath !== path || fetch.isPending) return;
    fetch.reset();
    fetch.mutate(readPath);
  };
  // "Compared with": saved in Overlook's settings, then read again.
  const choose = useMutation({
    mutationFn: ({ p, branch }: { p: string; branch: string | null }) =>
      setWorkingBranch(p, branch),
    onSuccess: (_data, { p }) => {
      void client.invalidateQueries({ queryKey: branchesKey(p) });
    },
  });
  const chooseProblem =
    choose.error && choose.variables?.p === readPath
      ? {
          title: choose.error.message,
          action:
            choose.error instanceof CoreError
              ? choose.error.action
              : "Choose again. If it keeps failing, restart Overlook.",
        }
      : null;
  const branchNames = useMemo(
    () => (data ? [...new Set(data.list.branches.map((b) => b.name))].sort() : []),
    [data],
  );
  // The default rule: develop when the repository has it, else main.
  const defaultName = data
    ? branchNames.includes("develop")
      ? "develop"
      : data.list.bases.mainName
    : "";
  const choice = data && !data.list.preferredMissing ? (data.workingChoice ?? "") : "";
  const sortBy = (key: SortKey) =>
    setSort((s) =>
      s.key === key
        ? { key, dir: s.dir === "asc" ? "desc" : "asc" }
        : { key, dir: key === "name" ? "asc" : "desc" },
    );
  const ariaSort = (key: SortKey) =>
    sort.key === key ? (sort.dir === "asc" ? "ascending" : "descending") : undefined;

  const bases = data?.list.bases;
  const twoBases = !!bases && bases.workingRef !== bases.mainRef;
  const fetchedText = !data
    ? ""
    : data.fetched.kind === "at"
      ? `GitHub as of ${formatWhen(data.fetched.at)}`
      : data.fetched.kind === "never"
        ? "Never fetched"
        : "Last fetch unknown";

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
  } else if (branches.isPending || readPath !== path) {
    body = (
      <Card>
        <LoadingRows rows={6} label="Reading the branches" />
      </Card>
    );
  } else if (branches.error) {
    body = (
      <Card>
        <ErrorState
          title={branches.error.message}
          action={
            branches.error instanceof CoreError
              ? branches.error.action
              : "Press Refresh. If it keeps failing, restart Overlook."
          }
          onRetry={refresh}
          retryLabel="Refresh"
        />
      </Card>
    );
  } else if (branches.data?.state === "failed") {
    body = (
      <Card>
        <ErrorState
          title={branches.data.title}
          action={branches.data.action}
          onRetry={refresh}
          retryLabel="Refresh"
        />
      </Card>
    );
  } else if (data && bases) {
    body = (
      <>
        <Notices data={data} />
        {shown.length === 0 ? (
          <Card>
            <EmptyState
              icon={Search}
              title={filtering ? "No branches match" : "No branches"}
              action={
                filtering && (
                  <Button variant="secondary" onClick={clearFilters}>
                    Clear filters
                  </Button>
                )
              }
            />
          </Card>
        ) : (
          <div className="card table-card">
            <table className="data-table branch-table">
              <colgroup>
                <col className="br-col-name" />
                <col className="br-col-where" />
                <col className="br-col-merged" />
                {twoBases && <col className="br-col-main" />}
                <col className="br-col-vs" />
                <col className="br-col-commit" />
                <col className="br-col-when" />
              </colgroup>
              <thead>
                <tr>
                  <th scope="col" aria-sort={ariaSort("name")}>
                    <button type="button" className="sort-button" onClick={() => sortBy("name")}>
                      Branch
                    </button>
                  </th>
                  <th scope="col">Where</th>
                  <th scope="col">Merged into {bases.workingName}</th>
                  {twoBases && <th scope="col">On {bases.mainName}</th>}
                  <th scope="col" aria-sort={ariaSort("ahead")}>
                    <button type="button" className="sort-button" onClick={() => sortBy("ahead")}>
                      vs {bases.workingName}
                    </button>
                  </th>
                  <th scope="col">Last commit</th>
                  <th scope="col" aria-sort={ariaSort("updated")}>
                    <button type="button" className="sort-button" onClick={() => sortBy("updated")}>
                      Updated
                    </button>
                  </th>
                </tr>
              </thead>
              <tbody>
                {shown.map((b) => (
                  <BranchRow
                    key={b.name}
                    b={b}
                    data={data}
                    twoBases={twoBases}
                    onShowInGraph={onShowInGraph}
                  />
                ))}
              </tbody>
            </table>
          </div>
        )}
      </>
    );
  }

  return (
    <>
      <PageHeader
        title="Branches"
        info="Every branch of one repository: on this PC, on GitHub or both (as of the last fetch), whether it's merged into your working branch (develop when there is one, otherwise the default branch) and whether it reached main. It only reads."
        meta={
          data &&
          bases && (
            <>
              <span>
                <strong>{data.list.branches.length}</strong>{" "}
                {data.list.branches.length === 1 ? "branch" : "branches"}, compared with{" "}
                {bases.workingName}
              </span>
              <span className="checked-at">{fetchedText}</span>
            </>
          )
        }
        actions={
          <>
            <Tooltip content="Updates this repository's copies of its GitHub branches (git fetch, pinned to origin's branches; no local branches, tags or submodules).">
              <Button
                variant="secondary"
                icon={CloudDownload}
                busy={fetch.isPending}
                aria-disabled={fetch.isPending || !readPath}
                onClick={startFetch}
              >
                {fetchingHere ? "Fetching…" : fetchingName ? `Fetching ${fetchingName}…` : "Fetch"}
              </Button>
            </Tooltip>
            <Button
              icon={RefreshCw}
              busy={branches.isFetching}
              aria-disabled={branches.isFetching}
              onClick={refresh}
            >
              {branches.isFetching ? "Reading…" : "Refresh"}
            </Button>
          </>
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
          <label className="br-repo br-compare">
            <span className="br-repo-label">Compared with</span>
            <select
              value={choice}
              disabled={!data || choose.isPending}
              onChange={(e) => {
                if (!readPath) return;
                choose.mutate({ p: readPath, branch: e.target.value || null });
              }}
            >
              <option value="">Default ({defaultName || "develop or main"})</option>
              {branchNames.map((n) => (
                <option key={n} value={n}>
                  {n}
                </option>
              ))}
            </select>
          </label>
          <div className="pr-search" role="search">
            <Search aria-hidden size="1.1em" />
            <input
              type="search"
              aria-label="Search branches"
              value={query}
              placeholder="Branch, commit or author"
              onChange={(e) => setQuery(e.target.value)}
              onKeyDown={(e) => {
                if (e.key === "Escape") setQuery("");
              }}
            />
          </div>
          <div className="segmented" role="group" aria-label="Where">
            {PLACES.map((p) => (
              <button
                key={p.value}
                type="button"
                aria-pressed={place === p.value}
                onClick={() => setPlace(p.value)}
              >
                {p.value === "local" && data && !data.list.githubKnown ? "This PC" : p.label}
              </button>
            ))}
          </div>
          <button
            type="button"
            className="pr-toggle"
            aria-pressed={notMerged}
            onClick={() => setNotMerged((v) => !v)}
          >
            Not merged
          </button>
          <button
            type="button"
            className="pr-toggle"
            aria-pressed={inWorktree}
            onClick={() => setInWorktree((v) => !v)}
          >
            In a worktree
          </button>
        </div>
      )}
      {data && filtering && shown.length > 0 && (
        <p className="pr-filtered">
          <strong>
            {shown.length} of {data.list.branches.length} shown
          </strong>
          <button type="button" className="link-button" onClick={clearFilters}>
            Show all
          </button>
        </p>
      )}
      <p className="visually-hidden" role="status" aria-live="polite">
        {data && !branches.isFetching
          ? `${plural(data.list.branches.length, "branch", "branches")}${filtering ? `, ${shown.length} shown` : ""}`
          : ""}
      </p>
      {chooseProblem && (
        <div className="notice notice-warning" role="alert">
          <p className="tool-problem">{chooseProblem.title}</p>
          <p className="tool-action">
            <RichText text={chooseProblem.action} />
          </p>
        </div>
      )}
      {fetchProblem && (
        <div className="notice notice-warning" role="alert">
          <p className="tool-problem">{fetchProblem.title}</p>
          <p className="tool-action">
            <RichText text={fetchProblem.action} />
          </p>
        </div>
      )}
      {body}
    </>
  );
}

/** What the reading couldn't fully tell, with what to do. */
function Notices({ data }: { data: Extract<BranchesInfo, { state: "ok" }> }) {
  const notes: { key: string; title: string; action: string }[] = [];
  const missing = data.list.preferredMissing;
  if (missing) {
    notes.push({
      key: "choice",
      title: `${missing} isn't there any more, so branches are compared with ${data.list.bases.workingName}`,
      action: "Choose another branch in Compared with, or Default.",
    });
  }
  const m = data.mergedPrs;
  if (m.state === "failed") {
    notes.push({
      key: "prs",
      title: `${m.title}, so branches merged by a squash or rebase may show as not merged`,
      action: m.action,
    });
  } else if (m.state === "read" && !m.complete) {
    notes.push({
      key: "prs-partial",
      title:
        "This repository has more merged pull requests than Overlook looks at, so branches merged by an older one may show as not merged",
      action: "Check those branches on GitHub before deleting them.",
    });
  }
  if (!data.list.githubKnown) {
    notes.push({
      key: "github",
      title: "No GitHub branches are known for this repository (no origin, or never fetched)",
      action: "Press Fetch to see what's on GitHub.",
    });
  }
  if (data.list.unparsed > 0) {
    notes.push({
      key: "unparsed",
      title: `${plural(data.list.unparsed, "line")} from Git couldn't be read, so some branches may be missing`,
      action: "Run `git branch -a` in this folder to see them.",
    });
  }
  if (notes.length === 0) return null;
  return (
    <div className="notice notice-warning" role="alert">
      {notes.map((n) => (
        <p key={n.key} className="row-note-line">
          <Mark status="warning" label={n.title} /> <RichText text={n.action} />
        </p>
      ))}
    </div>
  );
}

function BranchRow({
  b,
  data,
  twoBases,
  onShowInGraph,
}: {
  b: Branch;
  data: Extract<BranchesInfo, { state: "ok" }>;
  twoBases: boolean;
  onShowInGraph?: (branch: string) => void;
}) {
  const bases = data.list.bases;
  const place = placeLabel(b, data.list.githubKnown);
  const arrows = syncArrows(b);
  const main = mainLabel(b, bases);
  const wt = worktreeLabel(b);
  const vs = vsWorkingText(b);
  const commits = (n: number) => `${n} commit${n === 1 ? "" : "s"}`;
  return (
    <tr>
      <th scope="row">
        <span className="br-name" title={b.name}>
          <GitBranch aria-hidden size="0.95em" />
          <span className="br-name-text">{b.name}</span>
          {onShowInGraph && (
            <Tooltip content="Show in graph">
              <button
                type="button"
                className="icon-button br-graph"
                aria-label={`Show ${b.name} in the graph`}
                onClick={() => onShowInGraph(b.name)}
              >
                <GitGraph aria-hidden size="0.95em" />
              </button>
            </Tooltip>
          )}
        </span>
        {b.current && <span className="br-here">checked out here</span>}
        {wt && (
          <span className="br-wt">
            <Cell label={wt} />
          </span>
        )}
      </th>
      <td>
        <span className="marks">
          <Cell label={place} />
          {/* The counts are in the Where label's tooltip already. */}
          {arrows && (
            <span className="mark mark-warning cell-num" aria-hidden>
              {arrows}
            </span>
          )}
        </span>
      </td>
      <td>
        <Cell label={mergedLabel(b.merged, bases)} />
      </td>
      {twoBases && <td>{main ? <Cell label={main} /> : null}</td>}
      <td className="cell-num">
        {vs && b.vsWorking ? (
          <Hint
            tip={`${commits(b.vsWorking.ahead)} not in ${bases.workingName}; ${commits(b.vsWorking.behind)} in ${bases.workingName} not here.`}
          >
            <span className="mark mark-quiet">{vs}</span>
          </Hint>
        ) : null}
      </td>
      <td>
        <span
          className="br-subject"
          title={`${b.lastCommit.subject}${b.lastCommit.author ? ` · ${b.lastCommit.author}` : ""}`}
        >
          {b.lastCommit.subject || "(no message)"}
          {b.lastCommit.author ? ` · ${b.lastCommit.author}` : ""}
        </span>
      </td>
      <td className="cell-muted">
        {b.lastCommit.at !== null ? (
          <span title={formatWhen(b.lastCommit.at)}>{formatDay(b.lastCommit.at)}</span>
        ) : (
          <Mark status="unknown" label="Unknown" />
        )}
      </td>
    </tr>
  );
}
