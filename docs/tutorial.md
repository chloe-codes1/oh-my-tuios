# Your first five minutes

Run `omt doctor` first. Fix any line that starts with `FAIL`.

## 1. Open the boss

```sh
omt boss
tuios attach boss
```

The boss is in tab 1 and the request board is in tab 2. If the agent asks whether you trust the folder, answer it. In Codex, approve the tuios hooks when it asks.

`ctrl+a` is the leader key: press it, let go, then press the next key. `ctrl+a 2` goes to the board and `ctrl+a 1` comes back.

## 2. Hand off some work

In Claude Code, type:

```
/spin List the five largest files in ~/Downloads. Do not delete anything.
```

In Codex, type `$spin` instead of `/spin`. In another agent, write `Use the spin skill:` and then the task. The boss registers the request as `R-001` and starts a task boss in the `requests` session.

## 3. Watch, or do something else

The board in tab 2 shows who has the request and what comes next. To look at the task boss, press `ctrl+a w` and choose `requests`. `ctrl+a d` leaves tuios with everything still running, and `tuios attach boss` comes back.

## 4. See the result

Ask the boss: `What finished?` It reports the result with its evidence. Type `/done R-001` to accept it and clean up the panes.

Next: the [cheatsheet](cheatsheet.md) and the [boss workflow](workflow.md).
