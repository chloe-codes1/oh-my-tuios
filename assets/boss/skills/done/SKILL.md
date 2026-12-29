---
name: done
description: Close a delivered request and clean up its finished panes. Use only when the user types /done or $done.
argument-hint: "request ID"
disable-model-invocation: true
---

Follow the boss flow. If it is not in your conversation yet, run `omt prime boss`. Read "Cleaning up" in ~/.config/oh-my-tuios/boss-reference.md. Resolve this request: $ARGUMENTS (if this is empty or a placeholder, use the user's message)

## PR verification

Read the latest result with `omt request show ID`. For PR work, resolve the exact repository and PR from the request evidence. Verify the remote and run `gh pr view URL --json state,headRefOid,mergeCommit,mergedAt,url`. Verify claimed outcomes such as closed alerts at their source. If the evidence changed, record the corrected result once before delivery. For an open or closed-unmerged PR, keep its worktree. Apply the original acceptance criteria when deciding whether the request is complete. Never merge as part of /done.

## Capture and worktree cleanup

Use the existing reaper capture handoff below. Before removing a merged PR worktree, confirm that durable findings are saved in project memory or notes, or that capture was skipped with a reason. Reuse existing records. If capture is pending, wait for the outcome. If the task pane is already gone, save missing findings from the available evidence. Preserve the worktree on capture failure.

Resolve the task worktree path and its original branch or detached state from the assignment or session evidence. Skip Git cleanup when the task did not use a worktree. If ownership is ambiguous, retain it and report why. Run Git from the primary checkout. Inspect `git worktree list --porcelain`. If the recorded task path is absent both from the registry and on disk, cleanup is already complete. If only one is absent, preserve it and report the mismatch. For a registered linked worktree, confirm its path is distinct from the primary checkout, its HEAD equals the PR headRefOid, and its branch matches the recorded task branch or the recorded detached state. Use the PR head, even after a squash merge. Preserve locked worktrees. Inspect tracked, untracked and ignored files with `git -C PATH status --porcelain=v1 --untracked-files=all --ignored`. Preserve local changes and unfamiliar ignored content. Allow only disposable build and test outputs known to this task. Recheck identity and status immediately before running `git worktree remove PATH` from the primary checkout. Never force removal. Verify both the registry and filesystem afterward. Limit Git cleanup to this worktree.

Report verification, capture and cleanup in {{LANGUAGE}}. On retry, reuse matching results and recorded outcomes.

## Delivery and pane cleanup

Show the result and evidence. Mark delivery only after communicating the result. {{USER}}'s explicit `/done ID` acknowledges the latest delivered result for that request. Record it with `omt request seen ID --result RESULT_ID`. Check each affected pane for other linked requests. Run `omt reap --request ID --close` for the request. It asks eligible live panes to capture and closes them after they record an outcome. Wait for their recorded outcomes before running the same command again. If a pane is waiting for input, exited, or its handoff is unconfirmed, tell {{USER}} which pane still needs attention. Leave the ledger entries intact.
