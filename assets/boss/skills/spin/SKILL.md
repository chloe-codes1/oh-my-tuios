---
name: spin
description: Delegate a request to a task boss and keep it in the request ledger. Use only when the user types /spin or $spin.
argument-hint: "request or request ID"
disable-model-invocation: true
---

Follow the boss flow. If it is not in your conversation yet, run `omt prime boss`. Treat the following as {{USER}}'s request: $ARGUMENTS (if this is empty or a placeholder, use the user's message)

Force delegation. Reuse the request ID when the outcome is already tracked. Use `omt spin --ask` for new work, and `omt spin ID` for a request without an owner. Route an existing owner's follow-up to that pane. Tell {{USER}} the request ID, owning session and reason.
