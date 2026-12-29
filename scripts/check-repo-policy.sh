#!/usr/bin/env bash
# Public-repository rules (master-prompt §0): only README.md may be tracked as
# Markdown, no AI-tool attribution in commit messages, and no private names.
# Private names live in the untracked file .policy-names (one per line).
set -euo pipefail
cd "$(dirname "$0")/.."
fail=0

md=$(git ls-files '*.md' '**/*.md' | grep -v '^README\.md$' || true)
if [[ -n "$md" ]]; then
  echo "✖ Markdown files other than README.md are tracked (keep them local):" >&2
  echo "$md" >&2
  fail=1
fi

base=$(git merge-base HEAD origin/main 2>/dev/null || git rev-list --max-parents=0 HEAD | tail -1)
if git log --format='%B' "$base"..HEAD | grep -iqE 'co-authored-by|generated with|claude|chatgpt|copilot'; then
  echo "✖ A commit message on this branch mentions an AI tool or has a Co-Authored-By trailer." >&2
  fail=1
fi

if [[ -f .policy-names ]]; then
  while IFS= read -r name; do
    [[ -z "$name" || "$name" == \#* ]] && continue
    if git grep -I -i -q -F -- "$name" -- . ':!package-lock.json' ':!src-tauri/Cargo.lock'; then
      echo "✖ A private name from .policy-names appears in tracked files: $(git grep -I -i -l -F -- "$name" | head -3 | tr '\n' ' ')" >&2
      fail=1
    fi
    if git log --format='%B' "$base"..HEAD | grep -i -q -F -- "$name"; then
      echo "✖ A private name from .policy-names appears in a commit message on this branch." >&2
      fail=1
    fi
  done < .policy-names
fi

exit $fail
