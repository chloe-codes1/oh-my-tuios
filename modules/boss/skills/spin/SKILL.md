---
name: spin
description: Delegate a request to a task boss and keep it in the request ledger. Use only when the user types /spin or $spin.
argument-hint: "request or request ID"
disable-model-invocation: true
---

Read ~/.config/oh-my-tuios/boss-flow.md. Treat the following as {{USER}}'s request: $ARGUMENTS (if this is empty or a placeholder, use the user's message)

Force delegation. Reuse the request ID when the outcome is already tracked. Register new work before starting it. Use boss-spin for a new owner. Route an existing owner's follow-up to that pane. Tell {{USER}} the request ID, owning session and reason.
