import { useRef } from "react";
import { GitBranch, KeyRound, RefreshCw, Terminal, type LucideIcon } from "lucide-react";
import { CoreError } from "../../api/core";
import { useToolsStatus, type Check } from "../../api/tools";
import {
  Button,
  Card,
  ErrorState,
  InfoTip,
  LoadingRows,
  PageHeader,
  RichText,
  StatusChip,
  StatusIcon,
  type Status,
} from "../../ui/components";
import { formatClock } from "../../ui/time";
import { FoldersCard } from "./FoldersCard";

const ROWS: { key: "git" | "gh" | "signIn"; name: string; icon: LucideIcon; about: string }[] = [
  {
    key: "git",
    name: "Git",
    icon: GitBranch,
    about: "Overlook reads your repositories with the git installed on this PC. Required.",
  },
  {
    key: "gh",
    name: "GitHub CLI",
    icon: Terminal,
    about:
      "Used for pull requests and checks. Without it, Overlook still shows everything that lives on this PC.",
  },
  {
    key: "signIn",
    name: "GitHub sign-in",
    icon: KeyRound,
    about:
      "Overlook uses the GitHub CLI's existing sign-in. It never reads, stores or shows your token.",
  },
];

export function statusOf(check: Check): Status {
  return check.state;
}

export function SetupScreen() {
  const { data, error, isPending, isFetching, refetch } = useToolsStatus();
  const headingRef = useRef<HTMLHeadingElement>(null);

  // The button stays focusable while checking (aria-disabled, not disabled),
  // and after a retry from the error state focus moves to the card, since
  // the retry button it was on is gone.
  const recheck = (fromError = false) => {
    if (isFetching) return;
    void refetch().then((r) => {
      if (fromError && !r.error) headingRef.current?.focus();
    });
  };

  return (
    <>
      <PageHeader
        title="Setup"
        info="What Overlook needs on this PC, and where it looks for repositories. It only reads: it never changes a repository."
        actions={
          <Button
            icon={RefreshCw}
            busy={isFetching}
            aria-disabled={isFetching}
            onClick={() => recheck(Boolean(error))}
          >
            {isFetching ? "Checking…" : "Check again"}
          </Button>
        }
      />
      <div className="setup-grid">
        <Card className="tools-card">
          <div className="card-heading">
            <h2 ref={headingRef} tabIndex={-1}>
              Tools
            </h2>
            {data && <span className="checked-at">Checked at {formatClock(data.checkedAt)}</span>}
          </div>
          <p className="visually-hidden" role="status" aria-live="polite">
            {isFetching
              ? "Checking git, the GitHub CLI and your sign-in"
              : data
                ? `Tools checked at ${formatClock(data.checkedAt)}`
                : ""}
          </p>
          {isPending ? (
            <LoadingRows rows={3} label="Checking git, the GitHub CLI and your sign-in" />
          ) : error ? (
            <ErrorState
              title={error.message}
              action={
                error instanceof CoreError
                  ? error.action
                  : "Press Check again. If it keeps failing, restart Overlook."
              }
              onRetry={() => recheck(true)}
              retryLabel="Check again"
            />
          ) : (
            <ul className="tool-list">
              {ROWS.map((row) => {
                const check = data[row.key];
                const status = statusOf(check);
                return (
                  <li key={row.key} className="tool-row">
                    <StatusIcon status={status} />
                    <div className="tool-main">
                      <div className="tool-name">
                        <h3>{row.name}</h3>
                        <InfoTip label={row.name}>{row.about}</InfoTip>
                      </div>
                      {check.state === "ok" ? (
                        <p className="tool-detail">{check.label}</p>
                      ) : (
                        <>
                          <p className="tool-problem">{check.title}</p>
                          <p className="tool-action">
                            <RichText text={check.action} />
                          </p>
                        </>
                      )}
                    </div>
                    <StatusChip status={status} />
                  </li>
                );
              })}
            </ul>
          )}
        </Card>
        <FoldersCard />
      </div>
    </>
  );
}
