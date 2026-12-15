---
name: tuios-doctor
description: Check an oh-my-tuios setup and help fix what is wrong. Use when tuios, its keys, its agents or the boss do not work as expected, or the user asks to check their setup.
---

# tuios doctor

1. Run `omt doctor`. Each line starts with `ok`, `warn` or `FAIL`, and says how to fix it.
2. Explain the `FAIL` lines first, in plain words, with one fix for each.
3. Run a fix yourself only when it is `omt install` or a read-only check. Ask before anything else.
4. Leave these to the user, and give the exact step: logging in, choosing a terminal font, approving Codex hooks, restarting tuios. A restart ends running shells.
5. Run `omt doctor` again and report what changed.

For tuios itself, read `tuios --skill` and its topics instead of guessing a command or option.
