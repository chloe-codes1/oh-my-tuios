# Architecture

| Path | Content |
| --- | --- |
| `omt`, `oh_my_tuios/` | Setup, install, doctor and uninstall |
| `modules/look`, `modules/keys` | tuios settings |
| `modules/shell` | The script that `.zshrc` loads |
| `modules/agents` | Skills for any project |
| `modules/boss` | The boss commands, rules and skills |
| `tests/` | Tests with stand-ins for tuios and the agents |

Everything is Python with no packages to install. Files with `{{USER}}`, `{{LANGUAGE}}` or `{{HOME}}` are filled in on install. `modules/boss/bin/bossconfig.py` holds the settings and their defaults.

## Installing

Every change goes through `oh_my_tuios/files.py`, which records it in a manifest. There are three kinds:

- **A file of ours** is written with its hash. If the hash no longer matches, someone edited it: an update backs it up, and uninstall keeps it.
- **A file of yours** gets one marked block. Everything outside the marks is left alone.
- **A link** points to a command in the clone.

Running it again changes only what differs.

## The boss

```
boss-spin ───┐                        ┌─── boss-view (board, digest)
agents ──────┼──> boss-request ───────┼─── boss-notify (mail to the boss)
you ─────────┘    requests.jsonl      └─── tuios-reap (finished panes)
```

Only `boss-request` opens the ledger. The other commands run it and read its JSON output, so the rules about requests live in one place.

### The ledger

`requests.jsonl` is an append-only log with one event per line. The current state is the result of replaying it.

- A file lock serializes writers, and every write is synced to disk.
- A last line without a newline is an interrupted write. Readers skip it and the next writer removes it.
- Any other invalid line is an error that names the line.
- The file is created with mode 0600, because requests can contain private text.

### Terminal state is only a hint

tuios reports whether an agent is working, idle or waiting. The boss records that, but never closes a request because of it. An agent can stop without finishing. Only a delivered result makes a request `done`.

### Notifications

`boss-notify tick` runs on the schedule and records the state of registered panes, sends the digest once a day, sends due decisions at once, and sends new results when the boss is at rest. A failed send is tried again on the next run.

### Closing panes

`tuios-reap` considers a pane only when every request linked to it is done and its latest result was seen. The pane must have rested for 12 hours, or you must have run `/done`. It asks the agent to save its findings, and closes the pane on a later run. Without `--close` it only reports, and the schedule never passes `--close`.
