# Configuration

Settings are in `~/.config/oh-my-tuios/config.json`. `omt install` writes the flags you pass and keeps the rest. After editing the file by hand, run `omt install`.

| Key | Flag | Default | Meaning |
| --- | --- | --- | --- |
| `user_name` | `--user` | `the user` | What agents call you |
| `language` | `--language` | `English` | The language the boss uses with you. Ledger records stay in English |
| `agents` | `--agents` | the ones you have installed | Any of `claude`, `codex`, `opencode`, `cursor`, `copilot`, `pi`. `omt boss` starts the first one |
| `agent_command` | `--agent-command` | `codex --approve-for-me`, or your first agent without Codex | What `omt spin` starts. Any command. `omt spin --agent NAME` changes it for one request |
| `boss_command` | `--boss-command` | your first agent, without options | What `omt boss` starts. It must be your first agent. `claude --permission-mode acceptEdits` lets a Claude boss [open Codex](troubleshooting.md) |
| `workspace` | `--workspace` | `~` | Where new sessions open |
| `timezone` | `--timezone` | the system's | Used for deadlines and the digest |
| `digest_hour` | `--digest-hour` | `9` | The hour of the morning digest, 0 to 23 |
| `pr_watch` | `--pr-watch` | `false` | Tell the boss about [pull requests](#pull-requests) that need you |
| `modules` | module names | `look`, `keys`, `shell`, `agents`, `boss` | What `omt install` keeps up to date |

## Agents

| Agent | Instructions | Skills |
| --- | --- | --- |
| `claude` | `~/.claude/CLAUDE.md` | `~/.claude/skills/` |
| `codex` | `~/.codex/AGENTS.md` | `~/.agents/skills/` |
| `opencode` | `~/.config/opencode/AGENTS.md`, or `~/.claude/CLAUDE.md` | `~/.agents/skills/` |
| `copilot` | `~/.copilot/copilot-instructions.md` | `~/.agents/skills/` |
| `pi` | `~/.pi/agent/AGENTS.md` | `~/.agents/skills/` |
| `cursor` | none | `~/.agents/skills/` |

- OpenCode reads `CLAUDE.md` only while it has no `AGENTS.md` of its own. `omt` does not create one that would hide your `CLAUDE.md`.
- Cursor has no file for instructions that apply everywhere. The boss and its workers get theirs in the first prompt. After a long conversation, tell the boss to read `~/.config/oh-my-tuios/boss-flow.md` again.
- `omt doctor` cannot check the login of OpenCode, Copilot and Pi.
- Agents ask for approval as they always do. Only Codex starts with `--approve-for-me`. To change that, or to choose a model, set `--agent-command`, for example `--agent-command 'codex -m MODEL --approve-for-me'`.

Any other agent can do the work through `--agent-command`. Install its tuios integration, so that tuios sees when it rests:

```sh
tuios integration status         # lists the names
tuios integration install NAME
```

## Pull requests

`omt` can tell the boss when someone, or a bot, comments on or reviews your open pull request on GitHub, and when someone asks for your review. It needs [gh](https://cli.github.com), logged in, and the schedule:

```sh
omt install --schedule --pr-watch
omt notify pulls --dry-run        # see what it would send
```

It looks every five minutes while the boss is at rest, and mentions each one once. It only reads. The mail has the link and the author, without the title or the comment, because anyone can write those and an agent reads the mail. To stop it, set `pr_watch` to `false`.

## Change the look or the keys

Put your own value in tuios's `config.toml`. It wins over the files from oh-my-tuios. To see which file sets a key:

```sh
tuios config origin KEY
```

## Files

| Path | Content |
| --- | --- |
| `~/.config/oh-my-tuios/` | Settings, rendered rules, the shell script and the install manifest |
| `~/Library/Application Support/tuios/config.d/` | tuios settings (`~/.config/tuios/config.d/` on Linux) |
| `~/.claude/skills/`, `~/.agents/skills/` | Skills for your agents |
| `~/.zshrc`, the [instructions](#agents) of each agent, `~/.codex/config.toml` | One marked block each, or one marked line for Codex. That line is skipped if you have set it yourself |
| `~/.local/state/boss/requests.jsonl` | The ledger |
| `~/.claude/settings.json` | With `guards`: permission rules and one hook |
| `~/.config/oh-my-tuios/keep` | Pane names or IDs that `omt reap` must never close, one per line |
| `~/.local/state/oh-my-tuios/` | Logs and the state of `omt reap` |
| `~/Library/LaunchAgents/oh-my-tuios.*.plist` | The schedule, with `--schedule` |

## Environment variables

| Variable | Overrides |
| --- | --- |
| `BOSS_LEDGER` | The ledger file |
| `BOSS_SESSION`, `BOSS_PANE` | Where the boss is (`boss` and `boss`) |
| `BOSS_NOTIFY_STATE` | The record of sent notices |

## MCP servers and other add-ons

None are installed. Agents control tuios through its command line, so it needs no MCP server, and each server you add takes up context in every conversation. Add one when a task needs it. [Playwright MCP](https://github.com/microsoft/playwright-mcp), for browser work, is a useful one that needs no key.

## Plugins

`omt install plugins` adds the ones you do not have yet, through the plugin commands of Claude Code and Codex:

| Plugin | For |
| --- | --- |
| [pstack](https://github.com/cursor/plugins/tree/main/pstack) | Engineering skills: understand, plan, build, review. The [factory](factory.md) stages use them |
| [ponytail](https://github.com/DietrichGebert/ponytail) | Less code. Starts in its `lite` mode |
| [superpowers](https://github.com/obra/superpowers) | Brainstorming, test-driven development, debugging |
| Codex | Codex review inside Claude Code |

A plugin is other people's text that your agent follows. Read it before you add it.

## Update and uninstall

```sh
brew upgrade omt
omt install
```

To remove one module and keep the rest:

```sh
omt uninstall keys
```

Plugins stay installed.

`omt uninstall` removes the files and blocks it added and restores the ones it backed up. It keeps files you edited, your settings, your ledger, the programs, and the tuios agent integration.
