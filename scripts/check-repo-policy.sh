#!/usr/bin/env bash
# Public-repository rules (master-prompt §0): only README.md may be tracked as
# Markdown, no AI-tool attribution in commit messages, and no private names.
# Private names live in the untracked file .policy-names (one per line), so
# that part runs locally only; CI checks the rest.
set -euo pipefail
cd "$(dirname "$0")/.."
fail=0

md=$(git ls-files | grep -iE '\.(md|mdx|markdown)$' | grep -v '^README\.md$' || true)
if [[ -n "$md" ]]; then
  echo "✖ Markdown files other than README.md are tracked (keep them local):" >&2
  echo "$md" >&2
  fail=1
fi

# Commits on this branch; with no origin/main yet, every commit.
if base=$(git merge-base HEAD origin/main 2>/dev/null); then
  msgs=$(git log --format='%B' "$base"..HEAD)
else
  msgs=$(git log --format='%B' HEAD)
fi
if grep -iqE 'co-authored-by|generated with|\b(claude|chatgpt|copilot|anthropic|openai)\b' <<<"$msgs"; then
  echo "✖ A commit message on this branch mentions an AI tool or has a Co-Authored-By trailer." >&2
  fail=1
fi

if [[ -f .policy-names ]]; then
  while IFS= read -r name || [[ -n "$name" ]]; do
    name=${name%$'\r'}
    [[ -z "$name" || "$name" == \#* ]] && continue
    hits=$(git grep -I -i -l -F -- "$name" -- . ':!package-lock.json' ':!src-tauri/Cargo.lock' || true)
    if [[ -n "$hits" ]]; then
      echo "✖ A private name from .policy-names appears in tracked files: $(head -3 <<<"$hits" | tr '\n' ' ')" >&2
      fail=1
    fi
    # Git Bash's grep aborts on -i with -F, so compare lower-cased text.
    if grep -qF -- "${name,,}" <<<"${msgs,,}"; then
      echo "✖ A private name from .policy-names appears in a commit message on this branch." >&2
      fail=1
    fi
  done < .policy-names
fi

exit $fail
