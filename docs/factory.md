# Software factory

A factory here is not a swarm of agents that ships while you sleep. It is a fixed path from a request to a proven result, where each stage has a check and you appear only at the decisions.

```text
you            agree ─────────────── decide ─────────────── accept
                 │                     │                      ▲
task boss        └─> plan ──> build ──> prove ──────> report ─┘
                                │                ▲
fresh worker                    └───> review ────┘
```

## The stages

| Stage | Done when | pstack skill |
| --- | --- | --- |
| **Agree** | The outcome, one example that shows it, and what must not change are written down | `how`, `why` |
| **Plan** | The smallest change is chosen, and what to remove or reuse is known | `poteto-mode` |
| **Build** | A check that failed for the expected reason now passes | `poteto-mode` |
| **Prove** | The real thing ran, and its output is kept as evidence | `blast-radius` |
| **Review** | Someone who did not write it has tried to break it | `interrogate` |

The task boss records each stage as a step, so `omt board` shows where every change is. A small change can skip stages, and the report says which.

The stages are in [`task-brief.md`](../assets/boss/task-brief.md), which every delegated agent reads. Without the [plugins](configuration.md#plugins) they still work. The skills only make each stage better.

## The rules behind it

**You decide what and why. Agents decide how.** A question reaches you only when the answer changes the outcome, costs money, publishes something, or is hard to undo. It comes with a recommendation, so that "yes" is a full answer.

**The writer is not the judge.** The reviewer gets the diff and the agreed outcome, and not the reasoning of the writer. An explanation makes a wrong change look right.

**Evidence, not claims.** `omt request report` needs `--evidence`. "It should work" is not evidence. A command and its output are.

**Fix the factory, not only the product.** When the same mistake comes back, the fix belongs in a test, a type, a lint or a rule. Choose the first one in that list that can hold it. A rule in a prompt is the weakest, because a model can ignore it.

**Add agents last.** One agent with a good check beats five without one. Add a worker when a part is independent and has its own check.

## Try it

```text
/spin In ~/code/app, the login test fails now and then. Find out why and fix it. Do not change the public API.
```

Then watch the steps on the board. You should hear from it twice at most: once for a decision, if there is one, and once with the result.

## Credit

The stages lean on [pstack](https://github.com/cursor/plugins/tree/main/pstack) by Lauren Tan ([poteto](https://github.com/poteto)), and on its principles: subtract before you add, fix root causes, prove it works. The wording and any mistakes here are ours.
