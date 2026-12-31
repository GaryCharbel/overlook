import { useQueryClient } from "@tanstack/react-query";
import {
  ExternalLink,
  FolderSearch,
  GitPullRequest,
  RefreshCw,
  Search,
  Settings2,
  UserRound,
} from "lucide-react";
import { useMemo, useState } from "react";
import { CoreError } from "../../api/core";
import { useGithubLastGood, useRepoGithub } from "../../api/github";
import { useRepos } from "../../api/repos";
import { githubPaths } from "../repos/fold";
import { useGithubLogin } from "../../api/tools";
import { openPull } from "../../api/pulls";
import {
  Button,
  Card,
  EmptyState,
  ErrorState,
  InfoTip,
  LoadingRows,
  PageHeader,
  Mark,
  RichText,
  Tooltip,
} from "../../ui/components";
import { Hint, plural } from "../../ui/hint";
import { formatWhen } from "../../ui/time";
import { collect, group, GROUP_ORDER, type GroupKey, type PrRow } from "./rows";
import { checksLabel, isMine, matches, reasons } from "./words";

const GROUP: Record<GroupKey, { title: string; tip: string }> = {
  blocked: {
    title: "Blocked",
    tip: "Something known stands in the way of merging. Each row says what.",
  },
  unclear: {
    title: "Not sure yet",
    tip: "Overlook couldn't tell whether these can merge (GitHub still checking, or an answer it doesn't recognise). They're never counted as ready.",
  },
  ready: {
    title: "Ready to merge",
    tip: "GitHub says it can merge, every listed check passed, and nothing blocks it.",
  },
  draft: {
    title: "Drafts",
    tip: "Marked as drafts on GitHub. Anything else that blocks them is listed too.",
  },
};

export function PullsScreen({ onOpenSetup }: { onOpenSetup: () => void }) {
  const repos = useRepos();
  const client = useQueryClient();
  // The same list as Repositories (one shared reading): folded worktrees
  // aren't read twice or counted as failed twice (issue #51).
  const paths = useMemo(() => githubPaths(repos.data?.repos ?? []), [repos.data]);
  const github = useRepoGithub(paths);
  const lastGood = useGithubLastGood();
  const login = useGithubLogin() ?? null;
  const [query, setQuery] = useState("");
  const [mineOnly, setMineOnly] = useState(false);
  // Why the last "open on GitHub" failed, until the next one works.
  const [openError, setOpenError] = useState<{ title: string; action: string } | null>(null);
  const open = (url: string) => {
    openPull(url).then(
      () => setOpenError(null),
      (e: unknown) =>
        setOpenError(
          e instanceof CoreError
            ? { title: e.message, action: e.action }
            : {
                title: "Overlook couldn't open the browser",
                action: "Try again. If it keeps failing, restart Overlook.",
              },
        ),
    );
  };

  const collected = useMemo(() => {
    const byPath = new Map(github.data?.repos.map((r) => [r.path, r.github]) ?? []);
    return collect(repos.data?.repos ?? [], byPath, lastGood);
  }, [repos.data, github.data, lastGood]);

  const mineActive = mineOnly && !!login;
  const shown = collected.rows.filter(
    (row) => matches(row.pr, row.repo, query) && (!mineActive || isMine(row.pr, login)),
  );
  const groups = group(shown);
  const filtering = query.trim() !== "" || mineActive;
  const clearFilters = () => {
    setQuery("");
    setMineOnly(false);
  };
  const failedCount = collected.failed.reduce((n, f) => n + f.repos.length, 0);

  const onGithub = github.data?.repos.filter((r) => r.github.state !== "notGithub") ?? [];
  const githubReadOk = onGithub.some((r) => r.github.state === "ok");
  const allOffline =
    onGithub.length > 0 && onGithub.every((r) => r.github.state === "failed" && r.github.offline);

  const refresh = () => {
    // A GitHub read already under way isn't started again.
    void client.invalidateQueries({ queryKey: ["github"] }, { cancelRefetch: false });
  };

  const total = collected.rows.length;
  const repoCount = new Set(collected.rows.map((r) => r.repoPath)).size;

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
  } else if (repos.data.folders === 0) {
    body = (
      <Card>
        <EmptyState
          icon={FolderSearch}
          title="Choose where your repositories are"
          action={
            <Button icon={Settings2} onClick={onOpenSetup}>
              Add a folder in Setup
            </Button>
          }
        />
      </Card>
    );
  } else if (paths.length > 0 && !github.data && github.error) {
    body = (
      <Card>
        <ErrorState
          title={`Couldn't read GitHub: ${github.error.message}`}
          action={
            github.error instanceof CoreError
              ? github.error.action
              : "Press Refresh. If it keeps failing, restart Overlook."
          }
          onRetry={refresh}
          retryLabel="Refresh"
        />
      </Card>
    );
  } else if (paths.length > 0 && !github.data) {
    body = (
      <Card>
        <LoadingRows rows={4} label="Reading pull requests from GitHub" />
      </Card>
    );
  } else if (collected.onGithub === 0) {
    body = (
      <Card>
        <EmptyState
          icon={GitPullRequest}
          title={
            paths.length === 0
              ? "No repositories found in your folders"
              : "None of your repositories are on GitHub"
          }
          action={
            <Button variant="secondary" icon={Settings2} onClick={onOpenSetup}>
              Check your folders in Setup
            </Button>
          }
        />
      </Card>
    );
  } else {
    body = (
      <>
        <div className="pr-toolbar" role="search">
          <div className="pr-search">
            <Search aria-hidden size="1.1em" />
            <input
              type="search"
              aria-label="Search pull requests"
              value={query}
              placeholder="Title, repository, branch, author or #"
              onChange={(e) => setQuery(e.target.value)}
              onKeyDown={(e) => {
                if (e.key === "Escape") setQuery("");
              }}
            />
          </div>
          <Tooltip
            content={
              login
                ? `Only pull requests opened by ${login}`
                : "Overlook doesn't know your GitHub account yet. Check the sign-in in Setup."
            }
          >
            <button
              type="button"
              className="pr-toggle"
              aria-pressed={mineActive}
              aria-disabled={!login}
              onClick={() => login && setMineOnly((v) => !v)}
            >
              <UserRound aria-hidden size="1.1em" />
              Mine
            </button>
          </Tooltip>
        </div>

        {openError && (
          <div className="notice notice-warning" role="alert">
            <p className="tool-problem">{openError.title}</p>
            <p className="tool-action">
              <RichText text={openError.action} />
            </p>
          </div>
        )}

        {failedCount > 0 && (
          <div className="notice notice-warning" role="alert">
            <p className="tool-problem">
              {failedCount === 1
                ? "1 repository's pull requests couldn't be read, so they aren't listed"
                : `${failedCount} repositories' pull requests couldn't be read, so they aren't listed`}
            </p>
            <ul className="problem-list">
              {collected.failed.map((f) => (
                <li key={f.repos.map((r) => r.path).join("|")}>
                  <strong>{f.repos.map((r) => r.name).join(", ")}</strong>: {f.title}.{" "}
                  <RichText text={f.action} />
                </li>
              ))}
            </ul>
          </div>
        )}

        {filtering && shown.length > 0 && (
          <p className="pr-filtered">
            <strong>
              {shown.length} of {total} shown
            </strong>
            {mineActive ? " · only yours" : ""}
            {query.trim() ? ` · matching “${query.trim()}”` : ""}
            <button type="button" className="link-button" onClick={clearFilters}>
              Show all
            </button>
          </p>
        )}

        {collected.truncated.length > 0 && (
          <div className="notice notice-warning" role="note">
            <p className="tool-action">
              Only the newest 100 open pull requests are listed for {collected.truncated.join(", ")}
              . Open the repository on GitHub to see the rest.
            </p>
          </div>
        )}

        {total === 0 ? (
          collected.failed.length === 0 && (
            <Card>
              <EmptyState icon={GitPullRequest} title="No open pull requests" />
            </Card>
          )
        ) : shown.length === 0 ? (
          <Card>
            <EmptyState
              icon={Search}
              title="No pull requests match"
              action={
                <Button variant="secondary" onClick={clearFilters}>
                  Clear filters
                </Button>
              }
            />
          </Card>
        ) : (
          GROUP_ORDER.filter((key) => groups[key].length > 0).map((key) => (
            <section key={key} className="pr-group" aria-labelledby={`pr-group-${key}`}>
              <div className="pr-group-head">
                <h2 id={`pr-group-${key}`} className="pr-group-title">
                  <span className="figure">{groups[key].length}</span> {GROUP[key].title}
                </h2>
                <InfoTip label={GROUP[key].title}>{GROUP[key].tip}</InfoTip>
              </div>
              <div className="card table-card">
                <table className="data-table pr-table">
                  <colgroup>
                    <col className="pr-col-title" />
                    <col className="pr-col-why" />
                    <col className="pr-col-who" />
                  </colgroup>
                  <thead>
                    <tr>
                      <th scope="col">Pull request</th>
                      <th scope="col">What&apos;s in the way</th>
                      <th scope="col">Author</th>
                    </tr>
                  </thead>
                  <tbody>
                    {groups[key].map((row) => (
                      <PullRow key={`${row.repoPath}#${row.pr.number}`} row={row} onOpen={open} />
                    ))}
                  </tbody>
                </table>
              </div>
            </section>
          ))
        )}
      </>
    );
  }

  return (
    <>
      <PageHeader
        title="Pull requests"
        info="Every open pull request in your repositories on GitHub, grouped by what stands between it and merging. It only reads: nothing on GitHub is ever changed."
        meta={
          github.data &&
          collected.onGithub > 0 && (
            <>
              <span>
                <strong>{total}</strong> open in {plural(repoCount, "repository", "repositories")}
              </span>
              <span className="checked-at">
                {allOffline
                  ? "GitHub unreachable"
                  : githubReadOk
                    ? `GitHub ${formatWhen(github.data.fetchedAt)}`
                    : ""}
              </span>
            </>
          )
        }
        actions={
          <Button
            icon={RefreshCw}
            busy={github.isFetching}
            aria-disabled={github.isFetching}
            onClick={refresh}
          >
            {github.isFetching ? "Refreshing…" : "Refresh"}
          </Button>
        }
      />
      <p className="visually-hidden" role="status" aria-live="polite">
        {github.data && !github.isFetching
          ? `${plural(total, "open pull request")}${filtering ? `, ${shown.length} shown` : ""}`
          : ""}
      </p>

      {github.error && github.data && (
        <div className="notice notice-warning" role="alert">
          <p className="tool-problem">
            Couldn&apos;t refresh GitHub data: {github.error.message}. Showing data from{" "}
            {formatWhen(github.data.fetchedAt)}.
          </p>
          <p className="tool-action">
            {github.error instanceof CoreError ? github.error.action : "Press Refresh."}
          </p>
        </div>
      )}
      {body}
    </>
  );
}

function PullRow({ row, onOpen }: { row: PrRow; onOpen: (url: string) => void }) {
  const { pr } = row;
  // The checks total, unless a reason already speaks about the checks.
  const checksSaid =
    pr.blockers.some((b) => b.kind === "checksFailing" || b.kind === "checksRunning") ||
    pr.unclear.some((u) => u.kind === "checksUnknown" || u.kind === "checksNotListed");
  const checks = checksLabel(pr.checks);
  const updated = Date.parse(pr.updatedAt);
  const said = reasons(pr);
  return (
    <tr>
      <th scope="row">
        <Tooltip content="Open on GitHub">
          <button type="button" className="pr-title pr-open" onClick={() => onOpen(pr.url)}>
            {pr.title || "(no title)"}
            <ExternalLink aria-hidden size="0.85em" className="pr-open-icon" />
            <span className="visually-hidden"> (opens on GitHub)</span>
          </button>
        </Tooltip>
        <span className="pr-where">
          {row.repo} <span className="cell-num">#{pr.number}</span>
          <span className="pr-branch">
            {pr.head || "?"} <span aria-label="into">→</span> {pr.base || "?"}
          </span>
        </span>
      </th>
      <td>
        <span className="marks">
          {row.staleFrom !== undefined && (
            <Hint tip="GitHub couldn't be reached, so this is the last reading Overlook has. It may have changed since.">
              <Mark status="unknown" label={`Offline · from ${formatWhen(row.staleFrom)}`} />
            </Hint>
          )}
          {pr.state === "ready" && <Mark status="ok" label="Ready to merge" />}
          {said.map((r) => (
            <Hint key={r.text} tip={r.tip}>
              <Mark status={r.status} label={r.text} />
            </Hint>
          ))}
          {checksSaid ? null : checks ? (
            <Mark quiet={checks.status === "ok"} status={checks.status} label={checks.text} />
          ) : (
            <Mark quiet label="No checks" />
          )}
        </span>
      </td>
      <td className="pr-who">
        {pr.author && (
          <span>
            {pr.author}
            {pr.authorIsBot && <span className="tag tag-quiet pr-bot">bot</span>}
          </span>
        )}
        {!Number.isNaN(updated) && <span className="cell-muted">{formatWhen(updated / 1000)}</span>}
      </td>
    </tr>
  );
}
