#!/bin/bash
# Tests the scripts that decide about pull requests, with a fake gh.
set -euo pipefail
cd "$(dirname "$0")/.."
work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT
failed=0
same() { # NAME EXPECTED ACTUAL
  [ "$2" = "$3" ] || { printf 'FAILED %s\n  expected: %s\n  actual:   %s\n' "$1" "$2" "$3"; failed=1; }
}

# Files that only a person merges
only() { printf '%s\n' "$@" | scripts/person-only.sh | tr '\n' ' '; }
same "ordinary code" "" "$(only src/board/app.rs src/rebuild.rs tests/cli/setup.rs docs/tutorial.md docs/github/a.md)"
same "guarded files" ".github/workflows/ci.yml Cargo.lock src/config.rs src/setup/files.rs assets/boss/boss-flow.md " \
  "$(only .github/workflows/ci.yml src/board/app.rs Cargo.lock src/config.rs src/setup/files.rs assets/boss/boss-flow.md)"
same "what a build runs by itself" ".cargo/config.toml build.rs part/build.rs part/Cargo.toml rust-toolchain.toml rust-toolchain " \
  "$(only .cargo/config.toml build.rs part/build.rs part/Cargo.toml rust-toolchain.toml rust-toolchain)"
same "commands that people and agents copy" "README.md docs/install-with-an-agent.md " \
  "$(only README.md docs/install-with-an-agent.md)"
same "what agents load by themselves" ".claude/settings.json .mcp.json src/CLAUDE.md " \
  "$(only .claude/settings.json .mcp.json src/CLAUDE.md)"

# Descriptions
described() { scripts/check-description.sh "$1" 2> /dev/null && echo pass || echo refuse; }
full=$'## Goal\nA goal.\n\n## What changes\nA thing.\n\n## How it works\n```mermaid\nflowchart TD\n  A --> B\n```\n\n## Evidence\nRan it.'
same "a full description" pass "$(described 'feat: x' <<< "$full")"
same "a full description with Windows line ends" pass "$(described 'feat: x' <<< "${full//$'\n'/$'\r\n'}")"
same "the untouched template" refuse "$(described 'docs: x' < .github/pull_request_template.md)"
same "a feature without a flowchart" refuse "$(described 'feat: x' <<< "${full/mermaid/text}")"
same "a goal that is only a comment" refuse "$(described 'docs: x' <<< "${full/A goal./<!-- A goal. -->}")"
same "docs without a flowchart" pass "$(described 'docs: x' <<< "${full/mermaid/text}")"

# The whole automatic merge. The fakes write down what they are asked to change.
mkdir "$work/bin"
cat > "$work/bin/gh" <<'GH'
#!/bin/bash
case "$*" in
  "pr list"*) echo "7 abcdef0123" ;;
  "pr checks"*) exit "$CHECKS" ;;
  *--json\ title,body*) echo '{"title":"fix: a","body":"b"}' ;;
  *--json\ comments*) cat "$WORK/answer" ;;
  *--json\ state*) echo "$WANTED" ;;
  *pulls/7/files*) [ -z "$FILES" ] || echo "$FILES" ;;
  *tarball/abcdef0123*) tar -cz -C "$WORK" bin ;;
  "pr diff"*) echo "a diff" ;;
  "pr comment"*) cat > "$WORK/comment" ;;
  "api user"*) echo me@users.noreply.github.com ;;
  *) echo "$*" >> "$WORK/did" ;;
esac
GH
cat > "$work/bin/codex" <<'CODEX'
#!/bin/bash
work=$(cd "$(dirname "$0")/.." && pwd)
echo review >> "$work/did"
while [ "$1" != --output-last-message ]; do shift; done
cp "$work/verdict" "$2"
CODEX
chmod +x "$work"/bin/*
run() { # VERDICT CHECKS WANTED FILES [EARLIER-ANSWER]
  : > "$work/did"; : > "$work/comment"; echo "$1" > "$work/verdict"; echo "${5:-}" > "$work/answer"
  PATH=$work/bin:$PATH WORK=$work CHECKS=$2 WANTED=$3 FILES=$4 scripts/automerge.sh > /dev/null 2>&1 || true
  tr '\n' ';' < "$work/did"
}
good='{"verdict":"merge","reason":"Fine, @someone.","findings":[]}'
bad='{"verdict":"merge","reason":"Fine.","findings":[{"file":"a.rs","line":3,"problem":"Loses data."}]}'
merged="pr merge 7 --squash --match-head-commit abcdef0123 --author-email me@users.noreply.github.com;"
same "a good change" "review;$merged" "$(run "$good" 0 true src/time.rs)"
same "nobody is mentioned" "" "$(grep -o '@someone' "$work/comment" || true)"
same "the answer is kept" 1 "$(grep -cE '^<!-- abcdef0123-[0-9a-f]{12} merge -->$' "$work/comment")"
same "a failed check" "" "$(run "$good" 1 true src/time.rs)"
same "the label is gone" "review;" "$(run "$good" 0 false src/time.rs)"
same "a finding beats the verdict" "review;" "$(run "$bad" 0 true src/time.rs)"
same "the finding is posted" '- `a.rs:3` Loses data.' "$(grep 'a.rs' "$work/comment")"
same "a person decides" "review;" "$(run "${good/merge/person}" 0 true src/time.rs)"
same "no verdict" "review;" "$(run "" 0 true src/time.rs)"
same "a guarded file needs no review" "" "$(run "$good" 0 true $'src/time.rs\nCargo.lock')"
same "no list of files" "" "$(run "$good" 0 true "")"
same "reviewed before, merge failed then" "$merged" "$(run "" 0 true src/time.rs merge)"
same "reviewed before, a person decides" "" "$(run "$good" 0 true src/time.rs person)"

[ "$failed" = 0 ] && echo "All script tests pass."
exit "$failed"
