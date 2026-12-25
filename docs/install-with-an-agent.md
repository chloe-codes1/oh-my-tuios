# Install with an agent

This page is for a coding agent that sets up oh-my-tuios for someone. The person can also run `omt setup` and answer its questions without an agent.

## Before you change anything

1. Check what is there: `sw_vers`, `command -v brew tuios omt claude codex opencode cursor-agent copilot pi`.
2. Without Homebrew, stop and ask the person to install it from https://brew.sh. It needs their password.
3. Ask the person, in one message:
   - What should agents call you, and in which language?
   - Which agents do you use: `claude`, `codex`, `opencode`, `cursor`, `copilot`, `pi`? Which one runs the boss, and which one does the work?
   - If Claude Code runs the boss and Codex does the work: may the boss edit files without asking? It needs that to open Codex. If yes, add `--boss-command 'claude --permission-mode acceptEdits'`.
   - Do you want the optional modules `plugins`, `rules` or `guards`? Say what each one does, from the [README](../README.md#what-you-get).
   - Should a digest run every morning?

## Install

Install only what is missing, after the person agrees:

```sh
brew install chloe-codes1/tap/omt tuios
brew install --cask font-jetbrains-mono-nerd-font
```

Show the person the changes first, then run the same command without `--dry-run`. The first agent in `--agents` runs the boss.

```sh
omt install look keys shell agents boss \
  --user NAME --language LANGUAGE \
  --agents claude,codex --agent-command 'codex --approve-for-me' \
  --dry-run
```

Add optional modules to the list of names, and `--schedule` for the digest. To list every option:

```sh
omt install --help
```

## Check

Run `omt doctor` and fix each `FAIL` line.

Leave these to the person, with the exact step: logging in to each agent, choosing `JetBrainsMono Nerd Font Mono` as the terminal font, approving hooks, and opening a new terminal for `omt boss`.

Do not add permissions, change other settings or edit files by hand. If a command fails, show its output and ask.
