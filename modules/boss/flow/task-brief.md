# Reporting a delegated request

Use the request ID in your assignment. Read its original ask and current owner with `boss-request show ID`. Keep the user's constraints and acceptance criteria with that request.

## Task boss

Own the next action until the result reaches the top boss. Update the ledger whenever the next actor or follow-up date changes. Use `boss-request update ID --status waiting_external --actor NAME --next-action ACTION --follow-up DATE` when another person or system must respond. Use `waiting_on_me` only for a specific decision {{USER}} must make. Include your recommendation and the time by which an answer matters. Record a real deadline in `--due`.

Keep the request's steps current so the board works as a TODO list. Add one step per ticket or stage with `boss-request step ID add TEXT`. Move it with `boss-request step ID set KEY --state doing|waiting` and finish it with `boss-request step ID done KEY`. A waiting step names who acts in `--owner`. Record a decision {{USER}} must make as a waiting step whose text starts with `{{USER}}: `.

When delegating, give each worker a bounded assignment. Start it with `boss-spin ID --worker NAME --brief FILE --cwd DIR`. Workers start in your session and tab; do not pass `--session` for a worker. Register non-pane workers with `boss-request worker ID --name NAME --session SESSION --pane '' --progress TEXT`. Keep worker evidence and summarize progress for the boss. Close only your own finished worker panes after collecting their results.

When the requested outcome is ready, run `boss-request report ID --summary "Conclusion and why it matters" --summary-local "Short outcome in {{LANGUAGE}}" --evidence "File, URL, or verifiable result"`. Write the {{LANGUAGE}} summary in one or two sentences. Include any decision or remaining action that affects {{USER}}. Report the request ID and one sentence to the boss. Keep optional evidence on the request. A partial result belongs in an update with a next action. The top boss records delivery. {{USER}}'s response determines acknowledgement.

## Worker

Follow your assigned brief. Give the task boss a concise result, evidence and any open question. Update only your worker progress on the request. Leave the request status, delivery and acknowledgement to the task boss and top boss.
