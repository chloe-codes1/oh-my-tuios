#!/bin/bash
# Asks Codex, which can only read the given folder, whether a change may be merged. Prints the verdict as JSON.
# review.sh FOLDER, which holds pull-request.json, change.diff and the changed repository in after/
set -euo pipefail
prompt=$(cat "$(dirname "$0")/../.github/review.md")
work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT
cat > "$work/schema.json" <<'JSON'
{
  "type": "object", "additionalProperties": false, "required": ["verdict", "reason", "findings"],
  "properties": {
    "verdict": {"type": "string", "enum": ["merge", "person"]},
    "reason": {"type": "string"},
    "findings": {"type": "array", "items": {
      "type": "object", "additionalProperties": false, "required": ["file", "line", "problem"],
      "properties": {"file": {"type": "string"}, "line": {"type": "integer"}, "problem": {"type": "string"}}}}
  }
}
JSON
# The verdict becomes a public comment, so Codex must not see the rest of this computer: no other folder, no environment,
# no network, no tool of the account. --strict-config fails when Codex no longer knows one of these settings.
env -i HOME="$HOME" PATH="$PATH" codex exec --strict-config --ignore-user-config --ignore-rules --ephemeral \
  --skip-git-repo-check --cd "$1" \
  -c 'default_permissions="review"' \
  -c 'permissions.review.filesystem={":minimal"="read", ":tmpdir"="deny", ":slash_tmp"="deny", "/private/tmp"="deny", "/private/var/folders"="deny", ":workspace_roots"={"."="read"}}' \
  -c 'permissions.review.network.enabled=false' \
  -c 'web_search="disabled"' \
  -c project_doc_max_bytes=0 \
  --disable apps --disable plugins --disable hooks --disable browser_use --disable computer_use --disable multi_agent \
  -c 'model_reasoning_effort="high"' --model gpt-6-luna \
  --output-schema "$work/schema.json" --output-last-message "$work/verdict.json" - <<< "$prompt" >&2
jq -ce 'select(.verdict)' "$work/verdict.json"
