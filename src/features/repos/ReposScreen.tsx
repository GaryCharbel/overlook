import { FolderSearch, RefreshCw, Settings2 } from "lucide-react";
import { useQueryClient } from "@tanstack/react-query";
import { Fragment, useMemo, useState } from "react";
import { useGithubLastGood, useRepoGithub } from "../../api/github";
import { useRepoStatus } from "../../api/status";
import { foldWorktrees, worktreesLabel } from "./fold";
import { githubNote, RepoGithubLine } from "./RepoGithubLine";
import { ChangesCell, Dash, headText, UpstreamCell } from "./RepoStatusLine";
import { CoreError } from "../../api/core";
import { useRepos, type RepoEntry } from "../../api/repos";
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
import { formatClock, formatWhen } from "../../ui/time";

const KIND_LABEL: Record<Exclude<RepoEntry["kind"], "main">, { label: string; help: string }> = {
  worktree: {
    label: "Worktree",
    help: "A second working folder of another repository (git worktree).",
  },
  linked: {
    label: "Linked",
    help: "Its .git points somewhere else, for example a submodule checked out on its own.",
  },
};

export function ReposScreen({
  onOpenSetup,
  onOpenBranches,
}: {
  onOpenSetup: () => void;
  /** Opens a repository's branches. */
  onOpenBranches?: (path: string) => void;
}) {
  const { data, error, isPending, isFetching, refetch } = useRepos();
  // Announce "looking" only for scans the user started, not background ones.
  const [userScan, setUserScan] = useState(false);

  const scanAgain = () => {
    if (isFetching) return;
    setUserScan(true);
    void client.invalidateQueries({ queryKey: ["status"] });
    // A GitHub read already under way isn't started again (it reads every
    // repository through gh).
    void client.invalidateQueries({ queryKey: ["github"] }, { cancelRefetch: false });
    void refetch().finally(() => setUserScan(false));
  };
  const count = data?.repos.length ?? 0;
  const client = useQueryClient();
  const paths = useMemo(() => data?.repos.map((r) => r.path) ?? [], [data]);
  const status = useRepoStatus(paths);
  const github = useRepoGithub(paths);
  // The last successful GitHub reading per repository, so an offline
  // refresh shows those counts as old instead of losing them.
  const lastGood = useGithubLastGood();
  // "Not on GitHub" is decided on this PC, so it says nothing about whether
  // GitHub could be reached: only repositories on GitHub count here.
  const onGithub = github.data?.repos.filter((r) => r.github.state !== "notGithub") ?? [];
  const githubReadOk = onGithub.some((r) => r.github.state === "ok");
  const githubAllOffline =
    onGithub.length > 0 && onGithub.every((r) => r.github.state === "failed" && r.github.offline);
  const githubByPath = useMemo(
    () => new Map(github.data?.repos.map((r) => [r.path, r.github]) ?? []),
    [github.data],
  );
  // Folder names shared by more than one repository: those rows show their
  // path, so they can be told apart.
  const sharedNames = useMemo(() => {
    const seen = new Map<string, number>();
    for (const r of data?.repos ?? []) seen.set(r.name, (seen.get(r.name) ?? 0) + 1);
    return new Set([...seen].filter(([, n]) => n > 1).map(([name]) => name));
  }, [data]);
  // Worktrees fold into their repository's line (decision 13).
  const folded = useMemo(() => foldWorktrees(data?.repos ?? []), [data]);
  const readings = useMemo(
    () => new Map(status.data?.repos.map((r) => [r.path, r.reading]) ?? []),
    [status.data],
  );

  return (
    <>
      <PageHeader
        title="Repositories"
        info="Every Git repository Overlook found in your folders, up to 5 levels down. It skips dependency and build folders (node_modules, target, dist, build) and hidden folders; add deeper folders in Setup. It only reads: nothing in a repository is ever changed."
        meta={
          data &&
          data.folders > 0 && (
            <>
              <span>
                <strong>{folded.shown.length}</strong>{" "}
                {folded.shown.length === 1 ? "repository" : "repositories"} in {data.folders}{" "}
                {data.folders === 1 ? "folder" : "folders"}
              </span>
              <span className="checked-at">
                {status.data
                  ? `Status ${formatClock(status.data.checkedAt)}`
                  : `Scanned ${formatClock(data.scannedAt)}`}
                {githubAllOffline
                  ? " · GitHub unreachable"
                  : github.data && githubReadOk
                    ? ` · GitHub ${formatWhen(github.data.fetchedAt)}`
                    : ""}
              </span>
            </>
          )
        }
        actions={
          <Button icon={RefreshCw} busy={isFetching} aria-disabled={isFetching} onClick={scanAgain}>
            {isFetching ? "Scanning…" : "Scan again"}
          </Button>
        }
      />

      <p className="visually-hidden" role="status" aria-live="polite">
        {isFetching && (userScan || isPending)
          ? "Looking for repositories"
          : data && !isFetching
            ? `${count} ${count === 1 ? "repository" : "repositories"} found`
            : ""}
      </p>

      {isPending ? (
        <Card>
          <LoadingRows rows={4} label="Looking for repositories in your folders" />
        </Card>
      ) : error ? (
        <Card>
          <ErrorState
            title={error.message}
            action={
              error instanceof CoreError
                ? error.action
                : "Try again. If it keeps failing, restart Overlook."
            }
            onRetry={scanAgain}
          />
        </Card>
      ) : data.folders === 0 ? (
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
      ) : (
        <>
          {github.error && (
            <div className="notice notice-warning" role="alert">
              <p className="tool-problem">
                {github.data
                  ? `Couldn't refresh GitHub data: ${github.error.message}. Showing data from ${formatWhen(github.data.fetchedAt)}.`
                  : `Couldn't read GitHub: ${github.error.message}.`}
              </p>
              <p className="tool-action">
                {github.error instanceof CoreError ? github.error.action : "Press Scan again."}
              </p>
            </div>
          )}

          {status.error && status.data && (
            <div className="notice notice-warning" role="alert">
              <p className="tool-problem">
                Couldn't refresh the status: {status.error.message}. The cards show the last
                reading.
              </p>
              <p className="tool-action">
                {status.error instanceof CoreError ? status.error.action : "Press Scan again."}
              </p>
            </div>
          )}

          {(data.problems.length > 0 || data.truncated.length > 0) && (
            <div className="notice notice-warning" role="alert">
              {data.problems.length > 0 && (
                <details>
                  <summary className="tool-problem">
                    {data.problems.length === 1
                      ? "1 place couldn't be read, so repositories there may be missing"
                      : `${data.problems.length} places couldn't be read, so repositories there may be missing`}
                  </summary>
                  <ul className="problem-list">
                    {data.problems.map((p) => (
                      <li key={p.path}>
                        <span className="folder-path">{p.path}</span>: {p.detail}
                      </li>
                    ))}
                  </ul>
                  <p className="tool-action">
                    Check that these folders exist and that Windows lets you open them, then press
                    Scan again.
                  </p>
                </details>
              )}
              {data.truncated.map((folder) => (
                <p key={folder} className="tool-action">
                  <span className="folder-path">{folder}</span> holds so many subfolders that the
                  scan stopped early there. Add the folders inside it that hold your repositories
                  instead, in Setup.
                </p>
              ))}
            </div>
          )}

          {data.repos.length === 0 ? (
            <Card>
              <EmptyState
                icon={FolderSearch}
                title="No repositories found in your folders"
                action={
                  <Button variant="secondary" icon={Settings2} onClick={onOpenSetup}>
                    Check your folders in Setup
                  </Button>
                }
              />
            </Card>
          ) : (
            <div className="card table-card">
              <table className="data-table repo-table">
                <thead>
                  <tr>
                    <th scope="col">Repository</th>
                    <th scope="col">Branch</th>
                    <th scope="col">Local changes</th>
                    <th scope="col">Upstream</th>
                    <th scope="col">GitHub</th>
                  </tr>
                </thead>
                <tbody>
                  {folded.shown.map((r) => {
                    const reading =
                      readings.get(r.path) ??
                      (status.error
                        ? ({
                            state: "failed",
                            title: status.error.message,
                            action:
                              status.error instanceof CoreError
                                ? status.error.action
                                : "Press Scan again.",
                          } as const)
                        : undefined);
                    const gh =
                      githubByPath.get(r.path) ??
                      (github.error && !github.data
                        ? ({
                            state: "failed",
                            title: github.error.message,
                            action:
                              github.error instanceof CoreError
                                ? github.error.action
                                : "Press Scan again.",
                            offline: false,
                          } as const)
                        : undefined);
                    const worktrees = folded.worktreesOf.get(r.path) ?? [];
                    const withChanges = worktrees
                      .filter((w) => {
                        const wr = readings.get(w.path);
                        return (
                          wr?.state === "ok" &&
                          wr.status.changedEntries +
                            wr.status.untrackedItems +
                            wr.status.conflicted >
                            0
                        );
                      })
                      .map((w) => w.name);
                    const wtLabel = worktreesLabel(r, worktrees, withChanges);
                    const notes = [
                      reading?.state === "failed" ? reading : null,
                      githubNote(gh),
                    ].filter((n) => n !== null);
                    return (
                      <Fragment key={r.path}>
                        <tr>
                          <th scope="row" className="cell-strong">
                            <Tooltip content={`${r.path} · Show its branches`}>
                              <button
                                type="button"
                                className="repo-open"
                                onClick={() => onOpenBranches?.(r.path)}
                              >
                                {r.name}
                                <span className="visually-hidden">
                                  {sharedNames.has(r.name) ? ` (${r.path})` : ""}: show its branches
                                </span>
                              </button>
                            </Tooltip>
                            {sharedNames.has(r.name) && (
                              <span className="repo-path" aria-hidden>
                                {r.path}
                              </span>
                            )}
                            {r.kind !== "main" && (
                              <Tooltip content={KIND_LABEL[r.kind].help}>
                                <span className="tag repo-kind" tabIndex={0}>
                                  {KIND_LABEL[r.kind].label}
                                </span>
                              </Tooltip>
                            )}
                            {wtLabel && (
                              <Tooltip content={wtLabel.tip}>
                                <span
                                  className={`tag repo-kind${wtLabel.attention ? " tag-attention" : ""}`}
                                  tabIndex={0}
                                >
                                  {wtLabel.text}
                                  <span className="visually-hidden">: {wtLabel.tip}</span>
                                </span>
                              </Tooltip>
                            )}
                          </th>
                          <td className="cell-mono">
                            {reading?.state === "ok" ? (
                              headText(reading.status)
                            ) : reading ? (
                              <Dash />
                            ) : (
                              <span className="skeleton skeleton-chip" aria-hidden />
                            )}
                          </td>
                          <td>
                            <ChangesCell reading={reading} />
                          </td>
                          <td>
                            <UpstreamCell reading={reading} />
                          </td>
                          <td>
                            <RepoGithubLine lastGood={lastGood.get(r.path)} github={gh} />
                          </td>
                        </tr>
                        {notes.length > 0 && (
                          <tr className="row-note">
                            <td colSpan={5}>
                              {notes.map((n, i) => (
                                <p key={i} className="row-note-line">
                                  <Mark status="warning" label={n.title} />{" "}
                                  <RichText text={n.action} />
                                </p>
                              ))}
                            </td>
                          </tr>
                        )}
                      </Fragment>
                    );
                  })}
                </tbody>
              </table>
            </div>
          )}
        </>
      )}
    </>
  );
}
