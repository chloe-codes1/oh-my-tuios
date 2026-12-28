# Security

Please report a vulnerability through **Security > Report a vulnerability** on GitHub, not in a public issue.

## What to know before you use it

- **It starts agents that run commands on your machine.** The default, `codex --approve-for-me`, sends approval requests to Codex's automatic review inside its workspace-write sandbox. Set `agent_command` to something stricter if you want to approve each step.
- **An agent cannot start one with wider permissions than its own.** tuios enforces this. `omt setup` offers to let a Claude boss edit files without asking, because it cannot open Codex otherwise. The default is no.
- **The ledger is plain text.** It is readable only by your user. Do not put secrets or customer data in requests, results or evidence.
- **Text from agents is untrusted.** The rules tell the boss to treat pane output and mail as data. That is an instruction to a model, not a guarantee.
- **`omt setup` downloads programs.** It uses Homebrew, and Homebrew's official script if Homebrew is missing. It asks first unless you pass `--yes`. Once you have chosen `plugins`, every `omt install` downloads the ones that are missing. With `--pr-watch`, `omt notify` asks GitHub about your pull requests through `gh`, and only reads. The other commands make no network requests, but the agents they start do.
- **`guards` is a seat belt, not a sandbox.** It makes Claude Code ask before common commands that publish. A command written another way can get past it.
