---
name: here
description: Handle this request in the current boss conversation. Use only when the user types /here or $here.
argument-hint: "request or request ID"
disable-model-invocation: true
---

Follow the boss flow. If it is not in your conversation yet, run `omt prime boss`. Handle this request here: $ARGUMENTS (if this is empty or a placeholder, use the user's message)

Keep an existing ID for the same outcome. If it is already delegated, coordinate a handoff before doing the same work. Record any promise, follow-up or separate outcome. Answer {{USER}} here.
