<!-- The title is the changelog line: "fix: what changes for the user". -->

## Goal

<!-- The outcome in one or two sentences: who notices it, and how. -->

## What changes

| | Before | After |
| --- | --- | --- |
| | | |

## How it works

<!-- Draw the path that changed, from top to bottom: a wide chart is too small to read. Mark what is new. -->

```mermaid
flowchart TD
  A[Start] --> B{Decision}
  B -->|yes| C[New step]:::new
  B -->|no| D[As before]
  classDef new stroke:#2da44e,stroke-width:3px
```

## Evidence

<!--
What you ran and what it printed, or a screenshot. "It should work" is not evidence.
A fix needs a test in tests/ that fails without it. If that is impossible, add a line that starts with "No failing test:" and the reason.
-->

| Claim | Command | Result |
| --- | --- | --- |
| | | |

Not checked:
