#!/bin/bash
# Reviews and merges the pull requests that a maintainer labeled `automerge`, with the logins of this computer.
# Run it from a copy of main, so that a pull request cannot change the rules for itself. See CONTRIBUTING.md.
# automerge.sh [NUMBER COMMIT]
set -euo pipefail
cd "$(dirname "$0")/.."
export GH_HOST=github.com GH_REPO=chloe-codes1/oh-my-tuios

if [ $# = 0 ]; then
  gh pr list --label automerge --base main --json number,headRefOid,isDraft,isCrossRepository \
    --jq '.[] | select((.isDraft or .isCrossRepository) | not) | "\(.number) \(.headRefOid)"' |
    while read -r pr head; do
      scripts/automerge.sh "$pr" "$head" < /dev/null || echo "#$pr was not handled" >&2
    done
  exit
fi

pr=$1 head=$2
work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT
mkdir "$work/after"
gh pr checks "$pr" --required > /dev/null || { echo "#$pr waits for its checks"; exit 0; }
gh pr view "$pr" --json title,body > "$work/pull-request.json"

# The answer is kept in the comment, for this commit with this description.
key=$head-$(shasum -a 256 < "$work/pull-request.json" | cut -c1-12)
answer=$(gh pr view "$pr" --json comments \
  --jq "[.comments[] | select(.viewerDidAuthor) | .body | capture(\"<!-- $key (?<answer>merge|person) -->\").answer] | last // \"\"")

if [ -z "$answer" ]; then
  gh api "repos/$GH_REPO/pulls/$pr/files" --paginate --jq '.[] | .filename, (.previous_filename // empty)' > "$work/files"
  [ -s "$work/files" ] || { echo "#$pr has no files" >&2; exit 1; }
  person=$(scripts/person-only.sh < "$work/files")
  if [ -n "$person" ]; then
    verdict=$(jq -cn --arg files "$person" '{verdict: "person", findings: [],
      reason: "Only a person merges a change to these files:\n\n\($files | split("\n") | map("- `\(.)`") | join("\n"))"}')
  else
    gh pr diff "$pr" > "$work/change.diff"
    gh api "repos/$GH_REPO/tarball/$head" | tar -xz --strip-components 1 -C "$work/after"
    rm "$work/files"
    verdict=$(scripts/review.sh "$work")
  fi
  answer=$(jq -r 'if .verdict == "merge" and .findings == [] then "merge" else "person" end' <<< "$verdict")
  jq -r --arg head "${head:0:7}" --arg key "$key" --arg answer "$answer" '
    "**Review of \($head): \(if $answer == "merge" then "ready to merge" else "a person decides" end)**", "",
    .reason, "", (.findings[] | "- `\(.file):\(.line)` \(.problem)"), "",
    "[How this works](https://github.com/\(env.GH_REPO)/blob/main/CONTRIBUTING.md#automatic-merge)", "",
    "<!-- \($key) \($answer) -->"
    | gsub("@"; "@\u200b")' <<< "$verdict" |
    gh pr comment "$pr" --body-file -
fi

[ "$answer" = merge ] || { echo "#$pr waits for a person"; exit 0; }
wanted=$(gh pr view "$pr" --json state,isDraft,labels \
  --jq '.state == "OPEN" and (.isDraft | not) and any(.labels[]; .name == "automerge")')
[ "$wanted" = true ] || { echo "#$pr was stopped"; exit 0; }
gh pr merge "$pr" --squash --match-head-commit "$head" \
  --author-email "$(gh api user --jq '"\(.id)+\(.login)@users.noreply.github.com"')"
