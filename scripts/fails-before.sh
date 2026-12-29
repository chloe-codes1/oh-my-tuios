#!/bin/bash
# Proves that the tests of a change catch what it fixes: they must build and fail on the code before it.
# fails-before.sh BASE
set -euo pipefail
cd "$(dirname "$0")/.."
head=$(git rev-parse HEAD)
base=$(git merge-base "$1" "$head")
refuse() { echo "$1" >&2; exit 1; }

! git diff --quiet "$base" "$head" -- tests || refuse "No test in tests/ changed. Add one that fails without the fix."

before=$(mktemp -d)
trap 'git worktree remove --force "$before"' EXIT
git worktree add --quiet --detach "$before" "$base"
cd "$before"
git restore --source "$head" -- tests
cargo test --locked --test cli --no-run || refuse "The tests do not build on the code before the fix, so they prove nothing about it."
! cargo test --locked --test cli || refuse "Every test passes without the fix, so none of them proves it."
echo "The tests fail without the fix, as they should."
