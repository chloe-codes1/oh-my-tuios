---
name: tuios-doctor
description: Check or change an oh-my-tuios setup. Use when tuios, its keys, its agents or the boss do not work as expected, or the user asks to check their setup, switch agents or change a setting such as their language, modules or digest.
---

# tuios doctor

## Fix

1. Run `omt doctor`. Each line starts with `ok`, `warn` or `FAIL`, and says how to fix it.
2. Explain the `FAIL` lines first, in plain words, with one fix for each.
3. Run a fix yourself only when it is `omt install` or a read-only check. Ask before anything else.
4. Leave these to the user, and give the exact step: logging in, choosing a terminal font, approving Codex hooks, restarting tuios. A restart ends running shells.
5. Run `omt doctor` again and report what changed.

## Change

1. Read `omt install --help` and `~/.config/oh-my-tuios/config.json`. Find the option for what the user wants, for example `--agents opencode,codex` (the first one runs the boss), `--agent-command`, `--language` or a module name.
2. Run `omt install` with it and `--dry-run`, and show the user the changes.
3. After they agree, run it without `--dry-run`, then run `omt doctor`.

Keys and colors have no option. The user's own values go in tuios's `config.toml`, which wins over oh-my-tuios.

For tuios itself, read `tuios --skill` and its topics instead of guessing a command or option.
