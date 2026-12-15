---
name: handoff
description: Write a handoff so another agent, such as Codex or Claude Code, can continue this work in a new pane. Use when the user asks to hand off, switch agents or continue elsewhere.
---

# Handoff

1. Check the real state first: `git status`, the current branch, running processes and the last test result. Do not write it from memory.
2. Write one file in the project's temporary or notes folder with these parts:
   - **Goal**: what the user asked for, in their words, and how to tell it is done.
   - **State**: what is finished and verified, what is changed but not verified, what is not started.
   - **Decisions**: what the user decided and why. Include what they ruled out.
   - **Dead ends**: what was tried and why it failed.
   - **Next step**: one concrete action, with the file or command.
3. Leave out secrets and customer data.
4. Tell the user the path and the line to paste into the new agent: `Read PATH, then summarize the goal, state and next step before you change anything.`

Keep this pane open until the new agent has given a correct summary. Do not start the new agent unless the user asks.
