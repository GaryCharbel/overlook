import type { GithubInfo, GithubOk, LastGood } from "../../api/github";
import { Mark } from "../../ui/components";
import { formatWhen } from "../../ui/time";
import { Hint, plural, sentence } from "../../ui/hint";

/** Open pull requests and their checks for one repository row. A failure
 * that needs action is spelled out in the row's note (see `githubNote`). */
export function RepoGithubLine({
  github,
  lastGood,
}: {
  github: GithubInfo | undefined;
  /** The last successful reading, kept when a refresh can't reach GitHub. */
  lastGood?: LastGood;
}) {
  return (
    <span className="marks repo-github">
      <span className="visually-hidden">GitHub: </span>
      {!github ? (
        <span className="skeleton skeleton-chip" aria-hidden />
      ) : github.state === "failed" && github.offline && lastGood ? (
        // Offline with an earlier reading: those counts, marked as old.
        <>
          <Counts info={lastGood.info} />
          <Hint tip={sentence(github.title, github.action)}>
            <Mark status="unknown" label={`Offline · from ${formatWhen(lastGood.at)}`} />
          </Hint>
        </>
      ) : github.state === "notGithub" ? (
        <Hint tip="This repository's origin isn't a github.com address Overlook recognises (or it has no origin), so there are no pull requests to show.">
          <Mark quiet label="Not on GitHub" />
        </Hint>
      ) : github.state === "failed" && github.offline ? (
        <Hint tip={sentence(github.title, github.action)}>
          <Mark status="unknown" label="GitHub unreachable" />
        </Hint>
      ) : github.state === "failed" ? (
        <Mark status="warning" label="Can't read GitHub" />
      ) : (
        <Counts info={github} />
      )}
    </span>
  );
}

/** What a GitHub failure needs from you, for the row's note; offline is
 * not listed (it fixes itself and is marked in the row). */
export function githubNote(github: GithubInfo | undefined) {
  return github?.state === "failed" && !github.offline ? github : null;
}

function Counts({ info }: { info: GithubOk }) {
  return (
    <>
      <Hint
        tip={`${info.repo.owner}/${info.repo.name}: ${plural(info.prs.open, "open pull request")}${
          info.prs.drafts ? `, ${plural(info.prs.drafts, "draft")}` : ""
        }`}
      >
        <Mark
          quiet={info.prs.open === 0}
          label={
            info.prs.more
              ? `${info.prs.open}+ open PRs`
              : info.prs.open === 0
                ? "No open PRs"
                : plural(info.prs.open, "open PR")
          }
        />
      </Hint>
      {info.prs.failing > 0 && (
        <Hint tip="Pull requests with at least one failed check.">
          <Mark status="failed" label={`${plural(info.prs.failing, "PR")} failing`} />
        </Hint>
      )}
      {info.prs.running > 0 && (
        <Hint tip="Pull requests whose checks are still running (none failed).">
          <Mark status="running" label={`${plural(info.prs.running, "PR")} running`} />
        </Hint>
      )}
      {info.prs.unknown > 0 && (
        <Hint tip="Pull requests with a check result Overlook doesn't recognise. Open them on GitHub to see.">
          <Mark status="unknown" label={`${plural(info.prs.unknown, "PR")}: checks unknown`} />
        </Hint>
      )}
    </>
  );
}
