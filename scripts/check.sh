#!/usr/bin/env bash
# Runs CI's gates locally, with low concurrency (this PC runs other suites too).
set -euo pipefail
cd "$(dirname "$0")/.."

step() { printf '\n\033[1;34m▶ %s\033[0m\n' "$1"; }

step "Repository policy"
bash scripts/check-repo-policy.sh
step "Format (prettier, rustfmt)"
npx prettier --check .
cargo fmt --manifest-path src-tauri/Cargo.toml --check
step "Lint and types"
npx eslint .
npx tsc -b
step "Build frontend (tauri::generate_context! needs dist/)"
npx vite build --logLevel warn
step "Clippy"
cargo clippy --manifest-path src-tauri/Cargo.toml --all-targets -j 2 -- -D warnings
step "Tests"
npm test
cargo test --manifest-path src-tauri/Cargo.toml -j 2 -- --test-threads=2
step "Screens (Playwright, sample data)"
npx playwright test
printf '\n\033[1;32m✔ All checks passed\033[0m\n'
