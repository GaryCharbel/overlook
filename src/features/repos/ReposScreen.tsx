import { FolderGit2, FolderSearch, RefreshCw, Settings2 } from "lucide-react";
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
import { formatClock } from "../../ui/time";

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

  const scanAgain = () => {
    if (!isFetching) void refetch();
  };

  return (
    <>
      <PageHeader
        title="Repositories"
        info="Every Git repository Overlook found in your folders. It only reads them: nothing in a repository is ever changed."
        actions={
          <Button icon={RefreshCw} busy={isFetching} aria-disabled={isFetching} onClick={scanAgain}>
            {isFetching ? "Scanning…" : "Scan again"}
          </Button>
        }
      />

      <p className="visually-hidden" role="status" aria-live="polite">
        {isFetching
          ? "Looking for repositories"
          : data
            ? `${data.repos.length} repositories found`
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
            <span className="checked-at">Scanned at {formatClock(data.scannedAt)}</span>
          </div>

          {(data.problems.length > 0 || data.truncated) && (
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
              {data.truncated && (
                <p className="tool-action">
                  A folder held so many subfolders that the scan stopped early. Choose smaller
                  folders in Setup to see everything.
                </p>
              )}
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
                </li>
              ))}
            </ul>
          )}
        </>
      )}
    </>
  );
}
