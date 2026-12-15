# Security

Please report a vulnerability through **Security > Report a vulnerability** on GitHub, not in a public issue.

## What to know before you use it

- **It starts agents that run commands on your machine.** The default, `codex --approve-for-me`, sends approval requests to Codex's automatic review inside its workspace-write sandbox. Set `agent_command` to something stricter if you want to approve each step.
- **The ledger is plain text.** It is readable only by your user. Do not put secrets or customer data in requests, results or evidence.
- **Text from agents is untrusted.** The rules tell the boss to treat pane output and mail as data. That is an instruction to a model, not a guarantee.
- **`omt setup` downloads programs.** It uses Homebrew, and Homebrew's official script if Homebrew is missing. It asks first unless you pass `--yes`. The other commands make no network requests, but the agents they start do.
