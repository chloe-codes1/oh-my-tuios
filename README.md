<p align="center">
  <img src="docs/images/logo.svg" width="240" alt="Omt, a green terminal pane with a winking face and a red tie, between two small helpers">
</p>

<h1 align="center">oh-my-tuios</h1>

**A ready-made [tuios](https://github.com/Gaurav-Gosain/tuios) setup for agent-native engineering.** Go from a new Mac to a terminal where one agent, the boss, runs your other agents and keeps every request open until you have seen the result.

> Community project. Not affiliated with tuios.

![The boss on the left names one decision and one new result. The board on the right lists five requests by state.](docs/images/overview.png)

<sub>The boss, with `omt board` in a pane beside it. All screenshots show made-up data.</sub>

## Quick start

You need macOS and [Homebrew](https://brew.sh). `omt setup` asks before it installs a program.

```sh
brew install chloe-codes1/tap/omt
omt setup --dry-run   # see what it would do
omt setup
```

With Rust instead of Homebrew:

```sh
cargo install --locked --git https://github.com/chloe-codes1/oh-my-tuios
```

It asks which agents you use, installs what is missing (tuios, a font with icons, your agents), adds the settings, and lists the steps only you can do, such as logging in. If it stops halfway, run it again.

Or let an agent you already have do it. Paste this into it:

```text
Set up oh-my-tuios for me. Follow https://raw.githubusercontent.com/chloe-codes1/oh-my-tuios/main/docs/install-with-an-agent.md
```

Then open a new terminal:

```sh
omt boss            # open the boss and its request board
```

New here? Follow the [five-minute tutorial](docs/tutorial.md).

## Use the agents you like

| Agent | Name for `--agents` | Boss and workers | `plugins` | `guards` |
| --- | --- | --- | --- | --- |
| Claude Code | `claude` | yes | yes | yes |
| Codex | `codex` | yes | yes | |
| OpenCode | `opencode` | yes | | |
| Cursor CLI | `cursor` | yes | | |
| GitHub Copilot CLI | `copilot` | yes | | |
| Pi | `pi` | yes | | |

Choose your agents. The first one runs the boss:

```sh
omt install --agents opencode,codex
```

Choose the command that does the work:

```sh
omt install --agent-command 'claude --model sonnet'
```

Use another agent for one request:

```sh
omt spin R-001 --agent cursor
```

Claude Code and Codex are the ones used every day here. The others follow their documentation and need more testing: [tell us](CONTRIBUTING.md) what breaks. `--agent-command` takes any other program too. See [Configuration](docs/configuration.md#agents).

## What you get

| Module | What it adds |
| --- | --- |
| `look` | A dark theme, a main pane with helpers beside it, a sidebar of sessions and agents |
| `keys` | tmux keys on `ctrl+a`, vim movement, a popup of the boss. See the [cheatsheet](docs/cheatsheet.md) |
| `shell` | PATH setup, and a fix for flicker when tuios starts inside Warp |
| `agents` | tuios hooks for your agents, and the skills `capture`, `handoff`, `review-change` and `tuios-doctor` |
| `boss` | A request ledger, delegation, a live board, a morning digest, and the skills `spin`, `here`, `done` and `adopt` |

Take only what you want:

```sh
omt install look keys
```

Three more modules are added only when you ask:

| Module | What it adds |
| --- | --- |
| `plugins` | [pstack](https://github.com/cursor/plugins/tree/main/pstack), [ponytail](https://github.com/DietrichGebert/ponytail), [superpowers](https://github.com/obra/superpowers) and Codex review |
| `rules` | Short working rules for your agents |
| `guards` | Claude Code asks before it pushes or posts, and starts Codex only with `--approve-for-me` |

## The boss

![A task boss with four steps on the left, and its two workers on the right](docs/images/delegation.png)

```text
you ── boss ──┬── task boss R-001 ──┬── worker
              │                     └── worker
              ├── task boss R-002
              └── ledger: requests, steps, results, what you have seen
```

Running many agents is easy. Remembering what you asked, who has it, and which answers you never read is hard.

- **Every request has an owner and a next action.** It waits on an agent, on someone else, or on you.
- **"Done" is not the end.** A result is reported, delivered, then seen. Until you see it, it stays on your list.
- **Records outlive panes.** Closing a pane never closes a request.

tuios has its own task cards and delegation. Use those to hand work between agents. The boss adds the part about you: what you asked for and what you have seen.

The same parts make a small [software factory](docs/factory.md): agree, plan, build, prove, review, with you at the decisions and not at every step.

## It stays out of your files

- tuios settings go in `config.d`, and your own `config.toml` wins over them.
- `~/.zshrc` and the instructions of your agents (`CLAUDE.md`, `AGENTS.md`) get one marked block each. Skills you already have are kept.
- `omt uninstall` takes it all out and restores what was there.

## Commands

| Command | Purpose |
| --- | --- |
| `omt setup` | Guided setup |
| `omt install [MODULE...]` | Install or update modules, without installing programs |
| `omt doctor` | Check everything and say how to fix it |
| `omt boss` | Open the boss session |
| `omt request` | Read and write the request ledger |
| `omt spin` | Give a request to an agent in its own pane |
| `omt prime` | Print what an agent needs to begin: its rules and where things stand |
| `omt board`, `omt digest` | See every request, or only what needs you today |
| `omt reap` | Report the panes of finished requests, or close them |
| `omt uninstall [MODULE...]` | Undo the changes, all of them or one module |

## Documentation

- [Install with an agent](docs/install-with-an-agent.md)
- [Tutorial](docs/tutorial.md) and [cheatsheet](docs/cheatsheet.md)
- [Boss workflow](docs/workflow.md): one request from start to finish
- [Software factory](docs/factory.md): how a code change goes from request to proof
- [Configuration](docs/configuration.md): settings, files, MCP servers and other add-ons
- [Architecture](docs/architecture.md)
- [Troubleshooting](docs/troubleshooting.md): **read this if Codex panes exit at once**
- [Contributing](CONTRIBUTING.md), [Security](SECURITY.md), [Changelog](CHANGELOG.md)

## Status

Early. Developed on macOS with tuios 0.13.3. `omt setup` is macOS only. On Linux, `omt install` works if you install tuios yourself.

## License

[MIT](LICENSE)
