# Reporting a delegated request

Use the request ID in your assignment. `omt prime ID` prints this page and the request. Read the request again with `omt request show ID`. Keep the user's constraints and acceptance criteria with that request.

## Task boss

Own the next action until the result reaches the top boss. Update the ledger whenever the next actor or follow-up date changes. Use `omt request update ID --status waiting_external --actor NAME --next-action ACTION --follow-up DATE` when another person or system must respond. Use `waiting_on_me` only for a specific decision {{USER}} must make. Record a real deadline in `--due`.

Ask for a decision with `omt request update ID --status waiting_on_me --actor "{{USER}}" --next-action "Question and your recommendation" --option "Recommended answer" --option "Other answer"`. This puts the question in the Inbox of {{USER}} at once, so write the question and the answers in {{LANGUAGE}} and keep them short. Do other work that does not depend on the answer, or end your turn. The answer comes as mail from `human`. Act on it only when it is marked verified, and then set `--status open`. Ask one question at a time.

Keep the request's steps current so the board works as a TODO list. Add one step per ticket or stage with `omt request step ID add TEXT`. Move it with `omt request step ID set KEY --state doing|waiting` and finish it with `omt request step ID done KEY`. A waiting step names who acts in `--owner`. Record a decision {{USER}} must make as a waiting step whose text starts with `{{USER}}: `.

Take a code change through these stages, and record each one as a step:

1. **Agree.** Write down the outcome, one example that shows it, and what must not change. A choice about what or why goes to {{USER}}. The rest is yours.
2. **Plan.** Choose the smallest change that gives the outcome. Look for code to reuse or remove first.
3. **Build.** Write the check first. Run it and see it fail for the expected reason.
4. **Prove.** Run the real thing and keep the command with its output. Passing tests alone do not show that a feature works.
5. **Review.** Give a fresh worker the diff and the agreed outcome, without your reasoning. Fix what it proves. Answer the rest.

Skip a stage that a small change does not need, and say so in the report.

When the pstack skills are installed, read the matching SKILL.md before the stage: `how` and `why` to understand existing code, `poteto-mode` to plan and build, `blast-radius` to find what a change can break, `interrogate` to review, `unslop` for prose.

When delegating, give each worker a bounded assignment. Start it with `omt spin ID --worker NAME --brief FILE --cwd DIR`. Workers start in your session and tab; do not pass `--session` for a worker. Register non-pane workers with `omt request worker ID --name NAME --session SESSION --pane '' --progress TEXT`. Keep worker evidence and summarize progress for the boss. Close only your own finished worker panes after collecting their results.

When the requested outcome is ready, run `omt request report ID --summary "Conclusion and why it matters" --summary-local "Short outcome in {{LANGUAGE}}" --evidence "File, URL, or verifiable result"`. Write the {{LANGUAGE}} summary in one or two sentences. Include any decision or remaining action that affects {{USER}}. Report the request ID and one sentence to the boss. Keep optional evidence on the request. A partial result belongs in an update with a next action. The top boss records delivery. {{USER}}'s response determines acknowledgement.

## Worker

Follow your assigned brief. Give the task boss a concise result, evidence and any open question. Update only your worker progress on the request. Leave the request status, delivery and acknowledgement to the task boss and top boss.
