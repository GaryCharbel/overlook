import { GitPullRequest } from "lucide-react";
import type { GithubInfo } from "../../api/github";
import { StatusChip, Tooltip } from "../../ui/components";

function plural(n: number, one: string, many = `${one}s`) {
  return `${n} ${n === 1 ? one : many}`;
}

/** "Title. Action" without a doubled full stop. */
function sentence(title: string, action: string) {
  return `${title.replace(/[.\s]+$/, "")}. ${action}`;
}

/** A chip with a hover tooltip and the same words for screen readers. */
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

/** Open pull requests and their checks for one repository card. */
export function RepoGithubLine({ github }: { github: GithubInfo | undefined }) {
  return (
    <div className="repo-chips repo-github">
      <GitPullRequest aria-hidden size="1em" className="repo-github-icon" />
      <span className="visually-hidden">GitHub: </span>
      {!github ? (
        <span className="skeleton skeleton-chip" aria-hidden />
      ) : github.state === "notGithub" ? (
        <Hint tip="This repository's origin isn't a github.com address Overlook recognises (or it has no origin), so there are no pull requests to show.">
          <span className="tag tag-quiet">Not on GitHub</span>
        </Hint>
      ) : github.state === "failed" ? (
        <Hint tip={sentence(github.title, github.action)}>
          {github.offline ? (
            <StatusChip status="unknown" label="GitHub unreachable" />
          ) : (
            <StatusChip status="warning" label="Can't read GitHub" />
          )}
        </Hint>
      ) : (
        <>
          <Hint
            tip={`${github.repo.owner}/${github.repo.name}: ${plural(github.prs.open, "open pull request")}${
              github.prs.drafts ? `, ${plural(github.prs.drafts, "draft")}` : ""
            }`}
          >
            <span className="tag">
              {github.prs.more
                ? `${github.prs.open}+ open PRs`
                : github.prs.open === 0
                  ? "No open PRs"
                  : plural(github.prs.open, "open PR")}
            </span>
          </Hint>
          {github.prs.failing > 0 && (
            <Hint tip="Pull requests with at least one failed check.">
              <StatusChip status="failed" label={`${plural(github.prs.failing, "PR")} failing`} />
            </Hint>
          )}
          {github.prs.running > 0 && (
            <Hint tip="Pull requests whose checks are still running (none failed).">
              <StatusChip status="running" label={`${plural(github.prs.running, "PR")} running`} />
            </Hint>
          )}
          {github.prs.unknown > 0 && (
            <Hint tip="Pull requests with a check result Overlook doesn't recognise. Open them on GitHub to see.">
              <StatusChip
                status="unknown"
                label={`${plural(github.prs.unknown, "PR")}: checks unknown`}
              />
            </Hint>
          )}
        </>
      )}
    </div>
  );
}
