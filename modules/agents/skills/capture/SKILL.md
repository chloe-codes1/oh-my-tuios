---
name: capture
description: Save non-obvious findings, decisions and lessons from this conversation to the project's notes. Use when the user says capture, or before a finished agent pane is closed.
---

# Capture

Save only what a later reader could not learn from the code or the git history: why a choice was made, what was tried and failed, a quirk that took time to find.

1. Pick the place. Use the memory or notes location your instructions name. Otherwise use `docs/notes/` if the project has it. Otherwise ask the user once.
2. Look for an existing note on the topic and update it instead of adding a second one.
3. Write one short note per finding: the fact first, then the evidence (file, command or link), then when it applies. Use full dates.
4. Leave out secrets, tokens, personal data and customer data.
5. Reply with the path of each note. If nothing is worth saving, say so in one line and why.

Do not commit the note unless the user asks.
