# Troubleshooting

Start with `omt doctor`. In an agent, the `tuios-doctor` skill runs it and explains the result.

## A Codex pane exits as soon as it starts

The pane shows `invalid value 'untrusted' for '--ask-for-approval'`.

tuios does not let an agent start a child with wider permissions than its own. To enforce that, it can add `--ask-for-approval untrusted` to the command. Codex 0.174.0 and 0.177.4 reject that value. This was seen with tuios 0.13.3, when Claude Code started Codex.

Open the Codex pane yourself, outside an agent, then give it the request:

```sh
tuios list-agents -s SESSION --json    # find its window_id
boss-spin R-001 --session SESSION --reuse-pane WINDOW_ID --brief brief.md
```

## No digest arrives

- `boss-notify morning --dry-run` prints what would be sent. Before the digest hour it prints nothing.
- The session and the pane must both be named `boss`.
- The log is `~/.local/state/oh-my-tuios/digest.log`.

## "Session uses layout bsp"

`boss-spin` expects the master-stack layout. Press your leader key, then space, in that session. New sessions use it if you set `startup.layout` as in [`modules/look/tuios.toml`](../modules/look/tuios.toml).

## `boss-request: invalid ledger record at line N`

That line is damaged. Copy the ledger, then repair or remove the line by hand. oh-my-tuios does not guess.

## Icons show as boxes

Choose `JetBrainsMono Nerd Font Mono` in your terminal's font settings. Ghostty has the icons built in.

## The dock flickers or shows Warp messages

The tuios daemon was started from Warp without the `tuios` shell function. Finish your work, end the daemon with `tuios kill-server`, and start tuios from a new terminal. This ends every running pane.

## Agent state shows up late in the ledger

The hook that records it needs a tuios restart. Until then, the schedule checks every five minutes.
