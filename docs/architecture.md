# Architecture

`omt` is one Rust program. Everything it installs is compiled into it.

| Path | Content |
| --- | --- |
| `src/ledger/` | Requests: the model, the rules, the file |
| `src/request.rs` | `omt request` |
| `src/board/` | `omt board` and `omt digest` |
| `src/prime.rs` | `omt prime`: the rules and the state an agent begins with |
| `src/spin/` | `omt spin`: finds a tab, starts the agent, records the owner |
| `src/reap/` | `omt reap`: finished panes |
| `src/notify.rs` | `omt notify`: mail to the boss |
| `src/pulls.rs` | Reads which pull requests need you, through `gh` |
| `src/setup/` | `setup`, `install`, `uninstall`, `doctor`, `boss` |
| `src/tuios.rs` | Every call to tuios |
| `assets/` | Settings, skills and rules, one folder for each module |
| `tests/cli/` | Tests that run the real program in a temporary home |

Files in `assets/` can contain `{{USER}}`, `{{LANGUAGE}}`, `{{CONFIG}}` and `{{OMT}}`, which are filled in on install.

## The ledger

```text
omt spin ────┐                              ┌─── omt board, omt digest
agents ──────┼──> decide ──> event ──> file ┼─── omt notify
you ─────────┘    requests.jsonl            └─── omt reap
```

`requests.jsonl` is an append-only log with one event per line. The current state is the result of replaying it.

- **`decide` says no, `apply` does not.** `decide` checks a command against the current state and returns an event or an error. `apply` replays events. Neither one touches a file, so the rules are tested without one.
- A file lock serializes writers, and every write is synced to disk.
- A last line without a newline is an interrupted write. Readers skip it and the next writer removes it. Any other invalid line is an error that names the line.
- The file has mode 0600, because requests can contain private text.

## tuios behind a trait

Commands talk to tuios through the `Tuios` trait. The real one runs the `tuios` program with a timeout. Tests use one in memory, with panes that can be busy, vanish or refuse.

## Terminal state is only a hint

tuios reports whether an agent is working, idle or waiting. The ledger records that, but never closes a request because of it. An agent can stop without finishing. Only a delivered result makes a request `done`.

## Notifications

A decision does not wait for the schedule. `omt request update` first writes the ledger, then asks with `tuios ask-human`. Only the pane that owns the request asks, because tuios sends the answer to the pane that asked. When tuios refuses, the decision is still in the ledger: the command prints a warning, and running it again asks again.

`omt notify tick` runs on the schedule, every minute. It records the state of registered panes, sends the digest once a day, sends due decisions at once, and sends new results when the boss is at rest. With `pr_watch`, it also sends pull requests that need you when the boss is at rest. A failed send is tried again on the next run.

tuios wakes an agent at rest for a message, but not for the answer to its question. When such an agent has only answers to read, the schedule sends it a message. Then tuios tells it about both.

## Closing panes

`omt reap` considers a pane only when every request linked to it is done and its latest result was seen. The pane must have rested for 12 hours, or you must have run `/done`. It asks the agent to save its findings, and closes the pane on a later run. Without `--close` it only reports, and the schedule never passes `--close`.

## Installing

Every change goes through `src/setup/files.rs`, which saves a record in a manifest before it makes the change.

- **A file of ours** is written with its hash. If the hash no longer matches, someone edited it: an update backs it up, and uninstall keeps it.
- **A file of yours** gets one marked block. Everything outside the marks is left alone.
- **A file an older version installed** is removed when the new one no longer has it.

Running it again changes only what differs.
