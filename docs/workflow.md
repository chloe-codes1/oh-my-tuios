# Workflow

This page follows one request from start to finish. Your boss agent runs these commands for you. You can run any of them yourself.

## 1. Register

```sh
omt request add "Fix the flaky login test" --title "Flaky login test" --next-action "Reproduce it"
# R-001
```

Quick questions do not need a request. Register work when an agent promises an outcome, delegates, or has to wait.

## 2. Delegate

```sh
omt spin R-001 --cwd ~/code/app --brief brief.md
```

`omt spin --ask "Fix the flaky login test" --brief brief.md` does both steps at once.

This opens a task boss in an empty tab of the `requests` session and records it as the owner. Other placements:

| Option | Where the work goes |
| --- | --- |
| (none) | `requests`, then `requests-2` and so on when the tabs are full |
| `--big NAME` | A new session of its own |
| `--session NAME` | An existing session |
| `--session NAME --reuse-pane PANE_ID` | An agent that is already running |
| `--worker NAME --brief FILE` | A helper beside the task boss |

## 3. Track

```sh
omt request step R-001 add "Reproduce locally" --state doing
omt request step R-001 done s1
omt request update R-001 --status waiting_on_me --actor "Alex" --next-action "Retry or fix the race? I suggest the fix." --option "Fix it" --option "Retry"
```

| Status | Waiting for |
| --- | --- |
| `open` | The agent |
| `waiting_on_me` | Your decision |
| `waiting_external` | Another person, CI or a review |
| `done` | Nobody. The result was delivered |

When the agent that owns the request records a decision, the question goes to your tuios Inbox at once. Open the Inbox with `ctrl+a i` and press the number of an answer.

- Without `--option`, the answers are "Do what you suggest" and "I will answer in your pane".
- The agent gets the answer as mail. With the [schedule](configuration.md#files), an agent at rest hears of it within about a minute. Without it, the agent hears of it at its next prompt.
- An agent has one open question at a time. Its next decision comes as a message, and you write the answer. A question longer than 160 bytes comes with a message that has all of it.
- If you answered in the pane instead, press `d` on the question to remove it.

To put a decision off:

```sh
omt request snooze R-001 --follow-up 2026-12-20T09:00
```

![The board: one decision, one unread result, two requests in progress and one waiting](images/board.png)

```sh
omt board
```

This shows all of it live. Move to a request to see its workers and steps.

Agents that work on no request are listed under **Not In The Ledger**. Press Enter to look at one, or `a` to register it. Agents that another agent opened are left out.

## 4. Report, deliver, see

```sh
omt request report R-001 --summary "Fixed a race in the session cookie" --evidence "app/pull/42"
omt request deliver R-001   # the boss told you
omt request seen R-001      # you acknowledged it
```

![The details of a request, with its result, evidence and history](images/result.png)

These are separate on purpose. The task boss reports, the boss delivers, and only your reply counts as seen.

To continue a finished request:

```sh
omt request reopen R-001
```

To close one that nobody needs:

```sh
omt request cancel R-001 --reason "The feature was dropped"
```

Cancel does not stop an agent that still works on the request.

## 5. Clean up

`/done R-001` marks the result as seen, asks each finished agent to save what it learned, and closes its panes. Panes that are busy, waiting for input, focused, or tied to another open request stay open.
