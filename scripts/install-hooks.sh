#!/usr/bin/env bash
# Points git at the repository's hooks (.githooks). Run once per clone.
set -euo pipefail
cd "$(dirname "$0")/.."
git config core.hooksPath .githooks
echo "Hooks installed: pushes to main are blocked; checks run before each push."
