# oh-my-tuios

**A ready-made [tuios](https://github.com/Gaurav-Gosain/tuios) setup for agent-native engineering.** Go from a new Mac to a terminal where one agent, the boss, runs your other agents and keeps every request open until you have seen the result.

English | [한국어](README.ko.md)

> Community project. Not affiliated with tuios.

## Quick start

You need macOS and git. `omt setup` asks before it installs a program.

```sh
git clone https://github.com/chloe-codes1/oh-my-tuios ~/.oh-my-tuios
cd ~/.oh-my-tuios
./omt setup --dry-run   # see what it would do
./omt setup
```

It installs what is missing (Homebrew, tuios, a font with icons, Claude Code, Codex), adds the settings, and lists the steps only you can do, such as logging in. If it stops halfway, run it again.

Then open a new terminal:

```sh
omt boss            # open the boss and its request board
tuios attach boss
```

New here? Follow the [five-minute tutorial](docs/tutorial.md).

## What you get

| Module | What it adds |
| --- | --- |
| `look` | A dark theme, a main pane with helpers beside it, a sidebar of sessions and agents |
| `keys` | tmux keys on `ctrl+a`, vim movement, a popup of the boss. See the [cheatsheet](docs/cheatsheet.md) |
| `shell` | PATH setup, and a fix for flicker when tuios starts inside Warp |
| `agents` | tuios hooks for Claude Code and Codex, and the skills `capture`, `handoff` and `tuios-doctor` |
| `boss` | A request ledger, delegation, a live board, a morning digest, and the skills `spin`, `here`, `done` and `adopt` |

Take only what you want: `./omt install look keys`.

## The boss

```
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

## It stays out of your files

- tuios settings go in `config.d`, and your own `config.toml` wins over them.
- `~/.zshrc`, `CLAUDE.md` and `AGENTS.md` get one marked block each. Skills you already have are kept.
- `omt uninstall` takes it all out and restores what was there.

## Commands

| Command | Purpose |
| --- | --- |
| `omt setup` | Guided setup |
| `omt install [MODULE...]` | Install or update modules, without installing programs |
| `omt doctor` | Check everything and say how to fix it |
| `omt boss` | Open the boss session |
| `omt uninstall` | Undo the changes |

## Documentation

- [Tutorial](docs/tutorial.md) and [cheatsheet](docs/cheatsheet.md)
- [Boss workflow](docs/workflow.md): one request from start to finish
- [Configuration](docs/configuration.md): settings, files, MCP servers and other add-ons
- [Architecture](docs/architecture.md)
- [Troubleshooting](docs/troubleshooting.md): **read this if Codex panes exit at once**
- [Contributing](CONTRIBUTING.md), [Security](SECURITY.md), [Changelog](CHANGELOG.md)

## Status

Early. Developed on macOS with tuios 0.13.3. `omt setup` is macOS only. On Linux, `omt install` works if you install tuios yourself.

## License

[MIT](LICENSE)
