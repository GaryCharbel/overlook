import { FolderGit2, FolderSearch, RefreshCw, Settings2 } from "lucide-react";
import { useQueryClient } from "@tanstack/react-query";
import { useMemo, useState } from "react";
import { useRepoGithub, type GithubInfo, type GithubResult } from "../../api/github";
import { useRepoStatus } from "../../api/status";
import { RepoGithubLine } from "./RepoGithubLine";
import { RepoStatusLine } from "./RepoStatusLine";
import { CoreError } from "../../api/core";
import { useRepos, type RepoEntry } from "../../api/repos";
import {
  Button,
  Card,
  EmptyState,
  ErrorState,
  LoadingRows,
  PageHeader,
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

export function ReposScreen({ onOpenSetup }: { onOpenSetup: () => void }) {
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
  // The last successful GitHub reading per repository, kept so an offline
  // refresh shows those counts as old instead of losing them. Updated when
  // new data arrives (React's "store information from previous renders").
  type Good = { info: Extract<GithubInfo, { state: "ok" }>; at: number };
  // Starts empty, so data already cached when the screen mounts (after
  // visiting Setup) is remembered too.
  const [seenGithub, setSeenGithub] = useState<GithubResult | undefined>(undefined);
  const [lastGood, setLastGood] = useState(() => new Map<string, Good>());
  if (github.data && github.data !== seenGithub) {
    setSeenGithub(github.data);
    // Only repositories still in the list are kept.
    const listed = new Set(github.data.repos.map((r) => r.path));
    const next = new Map([...lastGood].filter(([path]) => listed.has(path)));
    for (const r of github.data.repos) {
      if (r.github.state === "ok") next.set(r.path, { info: r.github, at: github.data.fetchedAt });
    }
    setLastGood(next);
  }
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
  const readings = useMemo(
    () => new Map(status.data?.repos.map((r) => [r.path, r.reading]) ?? []),
    [status.data],
  );

  return (
    <>
      <PageHeader
        title="Repositories"
        info="Every Git repository Overlook found in your folders, up to 5 levels down. It skips dependency and build folders (node_modules, target, dist, build) and hidden folders; add deeper folders in Setup. It only reads: nothing in a repository is ever changed."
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
          <div className="repo-summary">
            <p className="repo-count">
              <span className="figure">{data.repos.length}</span>{" "}
              {data.repos.length === 1 ? "repository" : "repositories"}
              <span className="repo-count-sub">
                {" "}
                in {data.folders} {data.folders === 1 ? "folder" : "folders"}
              </span>
            </p>
            <span className="checked-at">
              {status.data
                ? `Status checked at ${formatClock(status.data.checkedAt)}`
                : `Scanned at ${formatClock(data.scannedAt)}`}
              {githubAllOffline
                ? " · GitHub unreachable"
                : github.data && githubReadOk
                  ? ` · GitHub data from ${formatWhen(github.data.fetchedAt)}`
                  : ""}
            </span>
          </div>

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
            <ul className="repo-grid">
              {data.repos.map((r) => (
                <li key={r.path} className="repo-card card">
                  <div className="repo-head">
                    <FolderGit2 aria-hidden size="1.25rem" className="folder-icon" />
                    <h2 className="repo-name">{r.name}</h2>
                    {r.kind !== "main" && (
                      <Tooltip content={KIND_LABEL[r.kind].help}>
                        <span className="tag" tabIndex={0}>
                          {KIND_LABEL[r.kind].label}
                        </span>
                      </Tooltip>
                    )}
                  </div>
                  <p className="repo-path">{r.path}</p>
                  <RepoStatusLine
                    reading={
                      readings.get(r.path) ??
                      (status.error
                        ? {
                            state: "failed",
                            title: status.error.message,
                            action:
                              status.error instanceof CoreError
                                ? status.error.action
                                : "Press Scan again.",
                          }
                        : undefined)
                    }
                  />
                  <RepoGithubLine
                    lastGood={lastGood.get(r.path)}
                    github={
                      githubByPath.get(r.path) ??
                      (github.error && !github.data
                        ? {
                            state: "failed",
                            title: github.error.message,
                            action:
                              github.error instanceof CoreError
                                ? github.error.action
                                : "Press Scan again.",
                            offline: false,
                          }
                        : undefined)
                    }
                  />
                </li>
              ))}
            </ul>
          )}
        </>
      )}
    </>
  );
}
