# Configuration

Settings are in `~/.config/oh-my-tuios/config.json`. `omt install` writes the flags you pass and keeps the rest. After editing the file by hand, run `omt install`.

| Key | Flag | Default | Meaning |
| --- | --- | --- | --- |
| `user_name` | `--user` | `the user` | What agents call you |
| `language` | `--language` | `English` | The language the boss uses with you. Ledger records stay in English |
| `agents` | `--agents` | the ones you have installed | `claude`, `codex` or both. `omt boss` starts the first one |
| `agent_command` | `--agent-command` | `codex --approve-for-me`, or `claude` without Codex | What `boss-spin` starts |
| `workspace` | `--workspace` | `~` | Where new sessions open |
| `timezone` | `--timezone` | the system's | Used for deadlines and the digest |
| `digest_hour` | `--digest-hour` | `9` | The hour of the morning digest, 0 to 23 |
| `modules` | module names | all | What `omt install` keeps up to date |

## Change the look or the keys

Put your own value in tuios's `config.toml`. It wins over the files from oh-my-tuios. `tuios config origin KEY` shows which file sets a key.

## Files

| Path | Content |
| --- | --- |
| `~/.config/oh-my-tuios/` | Settings, rendered rules, the shell script and the install manifest |
| `~/Library/Application Support/tuios/config.d/` | tuios settings (`~/.config/tuios/config.d/` on Linux) |
| `~/.local/bin/` | Links to the commands in your clone |
| `~/.claude/skills/`, `~/.agents/skills/` | Skills for Claude Code and Codex |
| `~/.zshrc`, `~/.claude/CLAUDE.md`, `~/.codex/AGENTS.md`, `~/.codex/config.toml` | One marked block each. The Codex setting is skipped if you have set it yourself |
| `~/.local/state/boss/requests.jsonl` | The ledger |
| `~/.config/tuios-reap/keep` | Pane names or ID prefixes that `tuios-reap` must never close, one per line |
| `~/Library/LaunchAgents/oh-my-tuios.*.plist` | The schedule, with `--schedule` |

## Environment variables

| Variable | Overrides |
| --- | --- |
| `BOSS_LEDGER` | The ledger file |
| `BOSS_CONFIG` | The settings file the boss commands read |
| `BOSS_SESSION`, `BOSS_PANE` | Where the boss is (`boss` and `boss`) |
| `BOSS_NOTIFY_STATE` | The record of sent notices |

## MCP servers and other add-ons

None are installed. Agents control tuios through its command line, so it needs no MCP server, and each server you add takes up context in every conversation. Add one when a task needs it. [Playwright MCP](https://github.com/microsoft/playwright-mcp), for browser work, is a useful one that needs no key.

For general engineering skills, see [superpowers](https://github.com/obra/superpowers).

## Update and uninstall

`git pull`, then `omt install`. If you move the clone, run `./omt install` from the new place.

`omt uninstall` removes the files and blocks it added and restores the ones it backed up. It keeps files you edited, your settings, your ledger, the programs, and the tuios agent integration.
