import { GitPullRequest } from "lucide-react";
import type { GithubInfo } from "../../api/github";
import { RichText, StatusChip } from "../../ui/components";
import { formatWhen } from "../../ui/time";
import { Hint, plural, sentence } from "../../ui/hint";

/** Open pull requests and their checks for one repository card. */
export function RepoGithubLine({
  github,
  lastGood,
}: {
  github: GithubInfo | undefined;
  /** The last successful reading, kept when a refresh can't reach GitHub. */
  lastGood?: { info: Extract<GithubInfo, { state: "ok" }>; at: number };
}) {
  // Offline with an earlier reading: show those counts, marked as old.
  if (github?.state === "failed" && github.offline && lastGood) {
    return (
      <div className="repo-chips repo-github">
        <GitPullRequest aria-hidden size="1em" className="repo-github-icon" />
        <span className="visually-hidden">GitHub: </span>
        <Counts info={lastGood.info} />
        <Hint tip={sentence(github.title, github.action)}>
          <StatusChip status="unknown" label={`Offline · from ${formatWhen(lastGood.at)}`} />
        </Hint>
      </div>
    );
  }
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
      ) : github.state === "failed" && github.offline ? (
        <Hint tip={sentence(github.title, github.action)}>
          <StatusChip status="unknown" label="GitHub unreachable" />
        </Hint>
      ) : github.state === "failed" ? (
        <div className="repo-github-failed">
          <StatusChip status="warning" label="Can't read GitHub" />
          <p className="tool-problem">{github.title}</p>
          <p className="tool-action">
            <RichText text={github.action} />
          </p>
        </div>
      ) : (
        <Counts info={github} />
      )}
    </div>
  );
}

function Counts({ info }: { info: Extract<GithubInfo, { state: "ok" }> }) {
  return (
    <>
      <Hint
        tip={`${info.repo.owner}/${info.repo.name}: ${plural(info.prs.open, "open pull request")}${
          info.prs.drafts ? `, ${plural(info.prs.drafts, "draft")}` : ""
        }`}
      >
        <span className="tag">
          {info.prs.more
            ? `${info.prs.open}+ open PRs`
            : info.prs.open === 0
              ? "No open PRs"
              : plural(info.prs.open, "open PR")}
        </span>
      </Hint>
      {info.prs.failing > 0 && (
        <Hint tip="Pull requests with at least one failed check.">
          <StatusChip status="failed" label={`${plural(info.prs.failing, "PR")} failing`} />
        </Hint>
      )}
      {info.prs.running > 0 && (
        <Hint tip="Pull requests whose checks are still running (none failed).">
          <StatusChip status="running" label={`${plural(info.prs.running, "PR")} running`} />
        </Hint>
      )}
      {info.prs.unknown > 0 && (
        <Hint tip="Pull requests with a check result Overlook doesn't recognise. Open them on GitHub to see.">
          <StatusChip
            status="unknown"
            label={`${plural(info.prs.unknown, "PR")}: checks unknown`}
          />
        </Hint>
      )}
    </>
  );
}
