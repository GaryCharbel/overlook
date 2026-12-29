//! Pull requests and what blocks them. Pure: reads what
//! `gh pr list --json <PR_FIELDS>` prints and decides, for each open pull
//! request, what stands between it and merging.
//!
//! Anything GitHub hasn't worked out yet, or reports in a form Overlook
//! doesn't recognise, is kept apart as "unclear" and never counts as ready.

use serde::{Deserialize, Serialize};

use super::github::{CheckJson, GithubRepo, PR_LIMIT, PrSummary, Verdict, valid_part, verdict};

/// The fields asked of `gh pr list --json`.
pub const PR_FIELDS: &str = "number,title,headRefName,baseRefName,author,isDraft,\
mergeable,mergeStateStatus,reviewDecision,statusCheckRollup,updatedAt";

/// How many failed check names are kept per pull request.
const MAX_FAILED_NAMES: usize = 5;

/// One open pull request, with its checks and what blocks it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PullRequest {
    pub number: u64,
    pub title: String,
    /// Built from the repository and number, never taken from GitHub's
    /// answer, so it's always a github.com pull request page.
    pub url: String,
    pub head: String,
    pub base: String,
    /// Login of the author; empty if GitHub didn't say (a deleted account).
    pub author: String,
    pub author_is_bot: bool,
    pub draft: bool,
    /// As GitHub printed it (ISO 8601), for sorting and display.
    pub updated_at: String,
    pub checks: Checks,
    /// What stands between it and merging, most pressing first.
    pub blockers: Vec<Blocker>,
    /// What Overlook couldn't tell. Never empty when `state` is `Unclear`.
    pub unclear: Vec<Unclear>,
    pub state: PrState,
}

/// Its checks, counted.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Checks {
    pub passed: u32,
    pub failed: u32,
    pub running: u32,
    /// In a state Overlook doesn't recognise: never counted as passed.
    pub unknown: u32,
    /// Names of the failed checks (at most `MAX_FAILED_NAMES`, no repeats).
    pub failed_names: Vec<String>,
}

/// Something known to stand in the way of merging.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum Blocker {
    /// Marked as a draft.
    Draft,
    /// Conflicts with its base branch.
    Conflicts,
    /// At least one check failed.
    ChecksFailing,
    /// A reviewer asked for changes.
    ChangesRequested,
    /// The repository requires an approving review it doesn't have yet.
    ReviewRequired,
    /// The repository requires it to be up to date with its base branch.
    BehindBase,
    /// Checks are still running.
    ChecksRunning,
    /// GitHub says it's blocked and none of the above explains why: most
    /// often a required check that hasn't reported yet, otherwise a rule
    /// such as signed commits or resolved conversations.
    BlockedByRules,
}

/// Something Overlook couldn't tell.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum Unclear {
    /// GitHub hasn't finished working out whether it can merge.
    StillChecking,
    /// Some checks are in a state Overlook doesn't recognise.
    ChecksUnknown,
    /// GitHub says a check isn't passing, but none listed failed, is
    /// running or is in an unknown state.
    ChecksNotListed,
    /// A value Overlook doesn't recognise, in one of GitHub's fields.
    Unrecognised { field: Field, value: String },
}

/// GitHub's fields whose values are judged.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum Field {
    Mergeable,
    MergeState,
    ReviewDecision,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum PrState {
    /// A draft (whatever else blocks it).
    Draft,
    /// At least one known blocker.
    Blocked,
    /// No known blocker, but something couldn't be told.
    Unclear,
    /// Every check passed or none ran, nothing blocks it, and GitHub says it
    /// can merge.
    Ready,
}

/// The open pull requests of one repository.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PullList {
    /// At most `PR_LIMIT`, in GitHub's order (newest first).
    pub prs: Vec<PullRequest>,
    /// More open pull requests exist than are listed.
    pub more: bool,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct PrJson {
    number: u64,
    #[serde(default, deserialize_with = "null_as_default")]
    title: String,
    #[serde(default, deserialize_with = "null_as_default")]
    head_ref_name: String,
    #[serde(default, deserialize_with = "null_as_default")]
    base_ref_name: String,
    #[serde(default)]
    author: Option<AuthorJson>,
    #[serde(default, deserialize_with = "null_as_default")]
    is_draft: bool,
    #[serde(default)]
    mergeable: Option<String>,
    #[serde(default)]
    merge_state_status: Option<String>,
    #[serde(default)]
    review_decision: Option<String>,
    #[serde(default, deserialize_with = "null_as_default")]
    status_check_rollup: Vec<CheckJson>,
    #[serde(default, deserialize_with = "null_as_default")]
    updated_at: String,
}

/// A field GitHub prints as `null` reads as its empty value instead of
/// failing the whole repository.
fn null_as_default<'de, D, T>(d: D) -> Result<T, D::Error>
where
    D: serde::Deserializer<'de>,
    T: Deserialize<'de> + Default,
{
    Ok(Option::<T>::deserialize(d)?.unwrap_or_default())
}

#[derive(Deserialize)]
struct AuthorJson {
    #[serde(default)]
    login: String,
    #[serde(default)]
    is_bot: bool,
}

fn upper(v: &Option<String>) -> String {
    v.as_deref().unwrap_or("").trim().to_ascii_uppercase()
}

fn count_checks(rollup: &[CheckJson]) -> Checks {
    let mut c = Checks::default();
    for check in rollup {
        match verdict(check) {
            Verdict::Fine => c.passed += 1,
            Verdict::Running => c.running += 1,
            Verdict::Unknown => c.unknown += 1,
            Verdict::Failed => {
                c.failed += 1;
                let name = check
                    .name
                    .as_deref()
                    .or(check.context.as_deref())
                    .unwrap_or("")
                    .trim();
                let name = if name.is_empty() {
                    "unnamed check"
                } else {
                    name
                };
                if c.failed_names.len() < MAX_FAILED_NAMES
                    && !c.failed_names.iter().any(|n| n == name)
                {
                    c.failed_names.push(name.to_string());
                }
            }
        }
    }
    c
}

/// Decides what blocks one pull request. `mergeable`, `merge_state` and
/// `review` are GitHub's values (any letter case, empty when absent).
fn judge(
    draft: bool,
    checks: &Checks,
    mergeable: &str,
    merge_state: &str,
    review: &str,
) -> (Vec<Blocker>, Vec<Unclear>, PrState) {
    let mut blockers = Vec::new();
    let mut unclear = Vec::new();
    let mut unrecognised = |field: Field, value: &str| {
        unclear.push(Unclear::Unrecognised {
            field,
            value: value.into(),
        })
    };

    if draft {
        blockers.push(Blocker::Draft);
    }

    // Conflicts: either field can say so.
    let conflicts = mergeable == "CONFLICTING" || merge_state == "DIRTY";
    if conflicts {
        blockers.push(Blocker::Conflicts);
    }
    if checks.failed > 0 {
        blockers.push(Blocker::ChecksFailing);
    }
    match review {
        "CHANGES_REQUESTED" => blockers.push(Blocker::ChangesRequested),
        "REVIEW_REQUIRED" => blockers.push(Blocker::ReviewRequired),
        // Approved, or no review is required.
        "APPROVED" | "" => {}
        other => unrecognised(Field::ReviewDecision, other),
    }
    if merge_state == "BEHIND" {
        blockers.push(Blocker::BehindBase);
    }
    if checks.running > 0 {
        blockers.push(Blocker::ChecksRunning);
    }

    let mut still_checking = false;
    let mut still_unstable = false;
    match mergeable {
        "MERGEABLE" | "CONFLICTING" => {}
        // Absent or not worked out yet.
        "" | "UNKNOWN" => still_checking = true,
        other => unrecognised(Field::Mergeable, other),
    }
    match merge_state {
        // Mergeable (hooks or not), failing optional checks (counted above),
        // or states already handled.
        "CLEAN" | "HAS_HOOKS" | "DIRTY" | "BEHIND" | "DRAFT" => {}
        // A check isn't passing. Normally it's one counted above; if none
        // is, GitHub and the listed checks disagree: never ready.
        "UNSTABLE" => {
            if checks.failed == 0 && checks.running == 0 && checks.unknown == 0 {
                still_unstable = true;
            }
        }
        "BLOCKED" => {
            // Review, failing or running checks are the usual reasons; if
            // none of them applies, a rule GitHub doesn't name blocks it.
            let explained = blockers.iter().any(|b| {
                matches!(
                    b,
                    Blocker::ChecksFailing
                        | Blocker::ChecksRunning
                        | Blocker::ChangesRequested
                        | Blocker::ReviewRequired
                        | Blocker::Conflicts
                        | Blocker::Draft
                )
            });
            if !explained {
                blockers.push(Blocker::BlockedByRules);
            }
        }
        "" | "UNKNOWN" => still_checking = true,
        other => unrecognised(Field::MergeState, other),
    }
    // Conflicts are already known for sure; "still checking" adds nothing.
    if still_checking && !conflicts {
        unclear.insert(0, Unclear::StillChecking);
    }
    if checks.unknown > 0 {
        unclear.push(Unclear::ChecksUnknown);
    }
    if still_unstable {
        unclear.push(Unclear::ChecksNotListed);
    }

    let state = if draft {
        PrState::Draft
    } else if !blockers.is_empty() {
        PrState::Blocked
    } else if !unclear.is_empty() {
        PrState::Unclear
    } else {
        PrState::Ready
    };
    (blockers, unclear, state)
}

/// Reads `gh pr list --json <PR_FIELDS>` output for `repo`. Ask gh for
/// `PR_LIMIT + 1` pull requests: `more` is only set when it returns more
/// than `PR_LIMIT`.
pub fn parse_pulls(stdout: &str, repo: &GithubRepo) -> Result<PullList, String> {
    let raw: Vec<PrJson> = serde_json::from_str(stdout)
        .map_err(|e| format!("GitHub's answer wasn't in the expected form ({e})"))?;
    let more = raw.len() > PR_LIMIT;
    let prs = raw
        .into_iter()
        .take(PR_LIMIT)
        .map(|p| {
            let checks = count_checks(&p.status_check_rollup);
            let merge_state = upper(&p.merge_state_status);
            // Either field saying draft makes it a draft: a disagreement is
            // never resolved as ready.
            let draft = p.is_draft || merge_state == "DRAFT";
            let (blockers, unclear, state) = judge(
                draft,
                &checks,
                &upper(&p.mergeable),
                &merge_state,
                &upper(&p.review_decision),
            );
            let (author, author_is_bot) = p
                .author
                .map_or((String::new(), false), |a| (a.login, a.is_bot));
            PullRequest {
                url: format!("https://github.com/{}/pull/{}", repo.slug(), p.number),
                number: p.number,
                title: p.title,
                head: p.head_ref_name,
                base: p.base_ref_name,
                author,
                author_is_bot,
                draft,
                updated_at: p.updated_at,
                checks,
                blockers,
                unclear,
                state,
            }
        })
        .collect();
    Ok(PullList { prs, more })
}

/// Whether `url` is exactly a github.com pull request page,
/// `https://github.com/<owner>/<name>/pull/<number>`, and nothing else: no
/// other host, scheme, port, user part, query, fragment or extra path. The
/// only links Overlook opens in the browser.
pub fn is_pull_url(url: &str) -> bool {
    let Some(rest) = url.strip_prefix("https://github.com/") else {
        return false;
    };
    let parts: Vec<&str> = rest.split('/').collect();
    matches!(
        parts.as_slice(),
        [owner, name, "pull", number]
            if valid_part(owner)
                && valid_part(name)
                && !number.is_empty()
                && number.len() <= 12
                && number.chars().all(|c| c.is_ascii_digit())
                && !number.starts_with('0')
    )
}

/// The counts shown on a repository card, from the same reading.
pub fn summarize(list: &PullList) -> PrSummary {
    let mut s = PrSummary {
        more: list.more,
        ..PrSummary::default()
    };
    for pr in &list.prs {
        s.open += 1;
        if pr.draft {
            s.drafts += 1;
        }
        let c = &pr.checks;
        if c.failed > 0 {
            s.failing += 1;
        } else if c.running > 0 {
            s.running += 1;
        } else if c.unknown > 0 {
            s.unknown += 1;
        }
    }
    s
}

#[cfg(test)]
mod tests {
    use super::*;

    fn repo() -> GithubRepo {
        GithubRepo {
            owner: "octo-org".into(),
            name: "app".into(),
        }
    }

    /// One pull request with the given JSON fields over a ready baseline.
    fn one(extra: &str) -> PullRequest {
        // `extra` is `,"field":value,...`; its fields replace the baseline's.
        let mut pr: serde_json::Value = serde_json::from_str(
            r#"{"number":7,"title":"Add things","headRefName":"feature/x",
            "baseRefName":"main","author":{"login":"octocat","is_bot":false},
            "isDraft":false,"mergeable":"MERGEABLE","mergeStateStatus":"CLEAN",
            "reviewDecision":"","statusCheckRollup":[],
            "updatedAt":"2026-12-29T10:00:00Z"}"#,
        )
        .unwrap();
        let over: serde_json::Value =
            serde_json::from_str(&format!("{{{}}}", extra.trim().trim_start_matches(','))).unwrap();
        for (k, v) in over.as_object().unwrap() {
            pr[k] = v.clone();
        }
        let mut list = parse_pulls(&format!("[{pr}]"), &repo()).unwrap();
        assert_eq!(list.prs.len(), 1);
        list.prs.remove(0)
    }

    const PASS: &str =
        r#"{"__typename":"CheckRun","name":"ci","status":"COMPLETED","conclusion":"SUCCESS"}"#;
    const FAIL: &str =
        r#"{"__typename":"CheckRun","name":"lint","status":"COMPLETED","conclusion":"FAILURE"}"#;
    const RUN: &str =
        r#"{"__typename":"CheckRun","name":"build","status":"IN_PROGRESS","conclusion":""}"#;

    #[test]
    fn a_clean_pull_request_is_ready() {
        let pr = one(&format!(r#","statusCheckRollup":[{PASS}]"#));
        assert_eq!(pr.state, PrState::Ready);
        assert!(pr.blockers.is_empty() && pr.unclear.is_empty());
        assert_eq!(pr.url, "https://github.com/octo-org/app/pull/7");
        assert_eq!((pr.head.as_str(), pr.base.as_str()), ("feature/x", "main"));
        assert_eq!(pr.author, "octocat");
        assert_eq!(pr.checks.passed, 1);
        // No checks at all is ready too: nothing failed.
        assert_eq!(one("").state, PrState::Ready);
        // Approved and mergeable with hooks: ready.
        let pr = one(r#","reviewDecision":"APPROVED","mergeStateStatus":"HAS_HOOKS""#);
        assert_eq!(pr.state, PrState::Ready);
    }

    #[test]
    fn each_blocker_in_plain_terms() {
        let cases: &[(&str, Blocker)] = &[
            (
                r#","mergeable":"CONFLICTING","mergeStateStatus":"DIRTY""#,
                Blocker::Conflicts,
            ),
            (
                r#","reviewDecision":"CHANGES_REQUESTED","mergeStateStatus":"BLOCKED""#,
                Blocker::ChangesRequested,
            ),
            (
                r#","reviewDecision":"REVIEW_REQUIRED","mergeStateStatus":"BLOCKED""#,
                Blocker::ReviewRequired,
            ),
            (r#","mergeStateStatus":"BEHIND""#, Blocker::BehindBase),
            (r#","mergeStateStatus":"BLOCKED""#, Blocker::BlockedByRules),
        ];
        for (extra, want) in cases {
            let pr = one(extra);
            assert_eq!(pr.blockers, vec![want.clone()], "{extra}");
            assert_eq!(pr.state, PrState::Blocked, "{extra}");
            assert!(pr.unclear.is_empty(), "{extra}");
        }
    }

    #[test]
    fn failing_checks_block_and_are_named() {
        // UNSTABLE: only optional checks failed; any failing check blocks.
        let pr = one(&format!(
            r#","mergeStateStatus":"UNSTABLE","statusCheckRollup":[{PASS},{FAIL},{FAIL},
            {{"__typename":"StatusContext","context":"deploy","state":"ERROR"}},
            {{"__typename":"CheckRun","name":"","status":"COMPLETED","conclusion":"TIMED_OUT"}}]"#
        ));
        assert_eq!(pr.blockers, vec![Blocker::ChecksFailing]);
        assert_eq!(pr.state, PrState::Blocked);
        assert_eq!(pr.checks.failed, 4);
        assert_eq!(pr.checks.passed, 1);
        assert_eq!(
            pr.checks.failed_names,
            vec!["lint", "deploy", "unnamed check"]
        );
    }

    #[test]
    fn failed_names_are_capped() {
        let many: Vec<String> = (0..9)
            .map(|i| format!(r#"{{"name":"c{i}","status":"COMPLETED","conclusion":"FAILURE"}}"#))
            .collect();
        let pr = one(&format!(r#","statusCheckRollup":[{}]"#, many.join(",")));
        assert_eq!(pr.checks.failed, 9);
        assert_eq!(pr.checks.failed_names.len(), MAX_FAILED_NAMES);
    }

    #[test]
    fn running_checks_block_until_they_finish() {
        let pr = one(&format!(
            r#","mergeStateStatus":"BLOCKED","statusCheckRollup":[{PASS},{RUN}]"#
        ));
        // Running checks explain BLOCKED, so no vague "blocked by rules".
        assert_eq!(pr.blockers, vec![Blocker::ChecksRunning]);
        assert_eq!(pr.checks.running, 1);
    }

    #[test]
    fn several_blockers_most_pressing_first() {
        let pr = one(&format!(
            r#","mergeable":"CONFLICTING","mergeStateStatus":"DIRTY",
            "reviewDecision":"CHANGES_REQUESTED","statusCheckRollup":[{FAIL},{RUN}]"#
        ));
        assert_eq!(
            pr.blockers,
            vec![
                Blocker::Conflicts,
                Blocker::ChecksFailing,
                Blocker::ChangesRequested,
                Blocker::ChecksRunning
            ]
        );
    }

    #[test]
    fn a_draft_is_a_draft_and_keeps_its_other_blockers() {
        let pr = one(&format!(
            r#","isDraft":true,"mergeStateStatus":"DRAFT","statusCheckRollup":[{FAIL}]"#
        ));
        assert_eq!(pr.state, PrState::Draft);
        assert_eq!(pr.blockers, vec![Blocker::Draft, Blocker::ChecksFailing]);
        assert!(pr.draft);
        // A draft that GitHub also calls BLOCKED isn't "blocked by rules".
        let pr = one(r#","isDraft":true,"mergeStateStatus":"BLOCKED""#);
        assert_eq!(pr.blockers, vec![Blocker::Draft]);
    }

    #[test]
    fn still_checking_is_never_ready() {
        for extra in [
            r#","mergeable":"UNKNOWN","mergeStateStatus":"UNKNOWN""#,
            r#","mergeable":"UNKNOWN""#,
            r#","mergeStateStatus":"UNKNOWN""#,
            r#","mergeable":null,"mergeStateStatus":null"#,
            r#","mergeable":"""#,
        ] {
            let pr = one(extra);
            assert_eq!(pr.state, PrState::Unclear, "{extra}");
            assert_eq!(pr.unclear, vec![Unclear::StillChecking], "{extra}");
            assert!(pr.blockers.is_empty(), "{extra}");
        }
        // Fields left out entirely (an older gh): unclear, not ready.
        let pr = parse_pulls(r#"[{"number":1}]"#, &repo())
            .unwrap()
            .prs
            .remove(0);
        assert_eq!(pr.state, PrState::Unclear);
        assert_eq!(pr.author, "");
    }

    #[test]
    fn known_blockers_outrank_unclear_ones() {
        let pr = one(&format!(
            r#","mergeable":"UNKNOWN","statusCheckRollup":[{FAIL}]"#
        ));
        assert_eq!(pr.state, PrState::Blocked);
        assert_eq!(pr.blockers, vec![Blocker::ChecksFailing]);
        // Still listed, so the screen can say it isn't the whole story.
        assert_eq!(pr.unclear, vec![Unclear::StillChecking]);
        // Known conflicts with merge state still being worked out: no
        // "still checking" on top.
        let pr = one(r#","mergeable":"CONFLICTING","mergeStateStatus":"UNKNOWN""#);
        assert_eq!(pr.blockers, vec![Blocker::Conflicts]);
        assert!(pr.unclear.is_empty());
    }

    #[test]
    fn unrecognised_values_are_unclear_not_fine() {
        let pr = one(r#","reviewDecision":"SOMETHING_NEW""#);
        assert_eq!(pr.state, PrState::Unclear);
        assert_eq!(
            pr.unclear,
            vec![Unclear::Unrecognised {
                field: Field::ReviewDecision,
                value: "SOMETHING_NEW".into()
            }]
        );
        assert_eq!(one(r#","mergeable":"MAYBE""#).state, PrState::Unclear);
        assert_eq!(
            one(r#","mergeStateStatus":"QUEUED""#).state,
            PrState::Unclear
        );
        // A check in a state Overlook doesn't know.
        let pr = one(r#","statusCheckRollup":[{"status":"COMPLETED","conclusion":"STALE"}]"#);
        assert_eq!(pr.state, PrState::Unclear);
        assert_eq!(pr.unclear, vec![Unclear::ChecksUnknown]);
        assert_eq!((pr.checks.unknown, pr.checks.passed), (1, 0));
    }

    #[test]
    fn values_in_any_letter_case() {
        let pr = one(
            r#","mergeable":"mergeable","mergeStateStatus":"clean","reviewDecision":"approved""#,
        );
        assert_eq!(pr.state, PrState::Ready);
    }

    #[test]
    fn bots_and_missing_authors() {
        let pr = one(r#","author":{"login":"app/dependabot","is_bot":true}"#);
        assert_eq!(
            (pr.author.as_str(), pr.author_is_bot),
            ("app/dependabot", true)
        );
        let pr = one(r#","author":null"#);
        assert_eq!((pr.author.as_str(), pr.author_is_bot), ("", false));
    }

    #[test]
    fn the_list_is_capped_and_flagged() {
        let many: Vec<String> = (0..PR_LIMIT + 1)
            .map(|i| format!(r#"{{"number":{i}}}"#))
            .collect();
        let list = parse_pulls(&format!("[{}]", many.join(",")), &repo()).unwrap();
        assert_eq!((list.prs.len(), list.more), (PR_LIMIT, true));
        let list = parse_pulls("[]", &repo()).unwrap();
        assert_eq!((list.prs.len(), list.more), (0, false));
    }

    #[test]
    fn malformed_answers_are_errors() {
        assert!(parse_pulls("not json", &repo()).is_err());
        assert!(parse_pulls(r#"{"number":1}"#, &repo()).is_err());
        assert!(parse_pulls(r#"[{"title":"no number"}]"#, &repo()).is_err());
    }

    #[test]
    fn serialises_for_the_screen() {
        let pr = one(&format!(
            r#","mergeStateStatus":"BEHIND","statusCheckRollup":[{FAIL}]"#
        ));
        let v = serde_json::to_value(&pr).unwrap();
        assert_eq!(v["state"], "blocked");
        assert_eq!(v["blockers"][0]["kind"], "checksFailing");
        assert_eq!(v["blockers"][1]["kind"], "behindBase");
        assert_eq!(v["checks"]["failedNames"][0], "lint");
        assert_eq!(v["authorIsBot"], false);
        let u = serde_json::to_value(Unclear::Unrecognised {
            field: Field::MergeState,
            value: "QUEUED".into(),
        })
        .unwrap();
        assert_eq!(
            u,
            serde_json::json!({"kind":"unrecognised","field":"mergeState","value":"QUEUED"})
        );
        // Every state's spelling.
        for (extra, want) in [
            ("", "ready"),
            (r#","isDraft":true"#, "draft"),
            (r#","mergeable":"UNKNOWN""#, "unclear"),
        ] {
            assert_eq!(
                serde_json::to_value(one(extra)).unwrap()["state"],
                want,
                "{extra}"
            );
        }
    }

    /// Review finding on PR #25: UNSTABLE with nothing failing was Ready.
    #[test]
    fn unstable_with_no_failing_check_listed_is_unclear() {
        let pr = one(&format!(
            r#","mergeStateStatus":"UNSTABLE","statusCheckRollup":[{PASS}]"#
        ));
        assert_eq!(pr.state, PrState::Unclear);
        assert_eq!(pr.unclear, vec![Unclear::ChecksNotListed]);
        // With the failing check listed, it's simply blocked by it.
        let pr = one(&format!(
            r#","mergeStateStatus":"UNSTABLE","statusCheckRollup":[{FAIL}]"#
        ));
        assert_eq!(pr.blockers, vec![Blocker::ChecksFailing]);
        assert!(pr.unclear.is_empty());
    }

    /// Review finding on PR #25: GitHub saying DRAFT without isDraft was Ready.
    #[test]
    fn a_draft_merge_state_makes_it_a_draft() {
        for extra in [
            r#","isDraft":false,"mergeStateStatus":"DRAFT""#,
            r#","mergeStateStatus":"draft""#,
        ] {
            let pr = one(extra);
            assert_eq!(pr.state, PrState::Draft, "{extra}");
            assert!(pr.draft, "{extra}");
            assert_eq!(pr.blockers, vec![Blocker::Draft], "{extra}");
        }
    }

    #[test]
    fn more_combinations() {
        // Behind its base with checks still running: both said.
        let pr = one(&format!(
            r#","mergeStateStatus":"BEHIND","statusCheckRollup":[{RUN}]"#
        ));
        assert_eq!(
            pr.blockers,
            vec![Blocker::BehindBase, Blocker::ChecksRunning]
        );
        // Approved, every check passed, but GitHub says blocked: a rule
        // GitHub doesn't name (often a required check not reported yet).
        let pr = one(&format!(
            r#","reviewDecision":"APPROVED","mergeStateStatus":"BLOCKED","statusCheckRollup":[{PASS}]"#
        ));
        assert_eq!(pr.blockers, vec![Blocker::BlockedByRules]);
        assert_eq!(pr.state, PrState::Blocked);
    }

    #[test]
    fn only_github_pull_request_pages_are_openable() {
        assert!(is_pull_url("https://github.com/octo-org/app/pull/7"));
        assert!(is_pull_url(
            "https://github.com/octo-org/sample.repo/pull/123"
        ));
        // Names GitHub allows, like an organisation's .github repository.
        assert!(is_pull_url("https://github.com/octo-org/.github/pull/2"));
        // Every link the rules build passes.
        assert!(is_pull_url(&one("").url));
        for bad in [
            "http://github.com/octo-org/app/pull/7",
            "https://github.com.evil.example/octo-org/app/pull/7",
            "https://evil.example/https://github.com/octo-org/app/pull/7",
            "https://github.com@evil.example/octo-org/app/pull/7",
            "https://github.com:8443/octo-org/app/pull/7",
            "https://github.com/octo-org/app/pull/7?x=1",
            "https://github.com/octo-org/app/pull/7#top",
            "https://github.com/octo-org/app/pull/7/files",
            "https://github.com/octo-org/app/pull/",
            "https://github.com/octo-org/app/pull/07",
            "https://github.com/octo-org/app/pull/7x",
            "https://github.com/octo-org/app/issues/7",
            "https://github.com/../app/pull/7",
            "https://github.com/octo org/app/pull/7",
            "https://github.com/octo-org/app/pull/7\n",
            "https://GitHub.com/octo-org/app/pull/7",
            "https://github.com\\evil.example/octo-org/app/pull/7",
            "https://github.com/octo-org/%2e%2e/pull/7",
            "https://github.com/octo-org%2Fapp/pull/7",
            "https://github.com/octo-org/app/pull/\u{ff17}",
            "https://github.com/oct\u{043e}-org/app/pull/7",
            "https://github.com/octo-org/app/pull/7 ",
            "https://github.com/octo-org/app/pull/7\r",
            "https://github.com/octo-org/app/pull/1234567890123",
            "file:///C:/Windows/System32/calc.exe",
            "javascript:alert(1)",
            "",
        ] {
            assert!(!is_pull_url(bad), "{bad}");
        }
    }

    fn summary(json: &str) -> PrSummary {
        summarize(&parse_pulls(json, &repo()).unwrap())
    }

    #[test]
    fn summarizes_pull_requests_and_checks() {
        // Shape gh 2.92 prints.
        let out = r#"[
          {"number":5,"isDraft":false,"statusCheckRollup":[
            {"__typename":"CheckRun","name":"ci","status":"COMPLETED","conclusion":"SUCCESS"},
            {"__typename":"CheckRun","name":"installer","status":"COMPLETED","conclusion":"SKIPPED"}]},
          {"number":4,"isDraft":true,"statusCheckRollup":[
            {"__typename":"CheckRun","name":"ci","status":"COMPLETED","conclusion":"FAILURE"},
            {"__typename":"CheckRun","name":"lint","status":"IN_PROGRESS","conclusion":""}]},
          {"number":3,"isDraft":false,"statusCheckRollup":[
            {"__typename":"CheckRun","name":"ci","status":"QUEUED","conclusion":null}]},
          {"number":2,"isDraft":false,"statusCheckRollup":[
            {"__typename":"StatusContext","context":"deploy","state":"ERROR"}]},
          {"number":1,"isDraft":false,"statusCheckRollup":[]}
        ]"#;
        assert_eq!(
            summary(out),
            PrSummary {
                open: 5,
                more: false,
                drafts: 1,
                failing: 2,
                running: 1,
                unknown: 0,
            }
        );
        assert_eq!(summary("[]"), PrSummary::default());
    }

    #[test]
    fn check_states_that_arent_clearly_fine_are_not_called_fine() {
        let one = |check: &str| {
            summary(&format!(
                r#"[{{"number":1,"isDraft":false,"statusCheckRollup":[{check}]}}]"#
            ))
        };
        let fine = |c: &str| {
            one(c)
                == PrSummary {
                    open: 1,
                    ..PrSummary::default()
                }
        };
        assert!(fine(r#"{"status":"COMPLETED","conclusion":"NEUTRAL"}"#));
        assert!(fine(r#"{"status":"COMPLETED","conclusion":"SKIPPED"}"#));
        assert!(fine(r#"{"state":"SUCCESS"}"#));
        for c in [
            r#"{"status":"COMPLETED","conclusion":""}"#,
            r#"{"status":"COMPLETED","conclusion":null}"#,
            r#"{"status":"COMPLETED","conclusion":"STALE"}"#,
            r#"{"status":"COMPLETED","conclusion":"SOMETHING_NEW"}"#,
            r#"{}"#,
        ] {
            assert_eq!(one(c).unknown, 1, "{c}");
        }
        for c in [
            r#"{"state":"PENDING"}"#,
            r#"{"state":"EXPECTED"}"#,
            r#"{"status":"WAITING"}"#,
        ] {
            assert_eq!(one(c).running, 1, "{c}");
        }
    }

    #[test]
    fn summary_flags_more_than_the_limit() {
        let many: Vec<String> = (0..PR_LIMIT + 1)
            .map(|i| format!(r#"{{"number":{i}}}"#))
            .collect();
        let json = format!("[{}]", many.join(","));
        let s = summary(&json);
        assert_eq!((s.open as usize, s.more), (PR_LIMIT, true));
        // The list and the counts agree.
        assert_eq!(parse_pulls(&json, &repo()).unwrap().prs.len(), PR_LIMIT);
    }

    /// Review note on PR #27: drafts are counted the way the rules decide
    /// them (either field saying draft), and check precedence holds within
    /// one pull request.
    #[test]
    fn summary_follows_the_rules() {
        let s = summary(r#"[{"number":1,"isDraft":false,"mergeStateStatus":"DRAFT"}]"#);
        assert_eq!(s.drafts, 1);
        let run = r#"{"status":"IN_PROGRESS"}"#;
        let unk = r#"{"status":"COMPLETED","conclusion":"STALE"}"#;
        let fail = r#"{"status":"COMPLETED","conclusion":"FAILURE"}"#;
        let s = summary(&format!(
            r#"[{{"number":1,"statusCheckRollup":[{run},{unk}]}}]"#
        ));
        assert_eq!((s.running, s.unknown), (1, 0));
        let s = summary(&format!(
            r#"[{{"number":1,"statusCheckRollup":[{unk},{fail}]}}]"#
        ));
        assert_eq!((s.failing, s.unknown), (1, 0));
    }

    #[test]
    fn null_text_fields_read_as_empty() {
        let pr = parse_pulls(
            r#"[{"number":3,"title":null,"headRefName":null,"baseRefName":null,
            "isDraft":null,"statusCheckRollup":null,"updatedAt":null}]"#,
            &repo(),
        )
        .unwrap()
        .prs
        .remove(0);
        assert_eq!(
            (pr.title.as_str(), pr.head.as_str(), pr.draft),
            ("", "", false)
        );
        // Still not ready: GitHub said nothing about merging.
        assert_eq!(pr.state, PrState::Unclear);
    }
}
