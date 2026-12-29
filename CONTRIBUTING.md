# Contributing

Bug reports and small, focused pull requests are welcome. For a larger change, open an issue first.

```sh
git clone https://github.com/chloe-codes1/oh-my-tuios
cd oh-my-tuios
git config core.hooksPath .githooks   # checks for private text before each commit
cargo test
```

The tests never touch your ledger, your home folder or a running tuios.

- The rules for code are in [AGENTS.md](AGENTS.md). They are the same for people and agents.
- CI runs the tests, `cargo fmt --check`, `cargo clippy` with warnings as errors, and the private text check. `main` takes only pull requests that pass.
- One pull request, one reason. It becomes one commit.
- The title follows [Conventional Commits](https://www.conventionalcommits.org): `fix(board): keep snoozed decisions visible`. A `feat`, `fix` or `perf` title becomes a line in the changelog, so say what changes for the user. Leave `CHANGELOG.md` alone.

In a bug report, include the output of `omt doctor`, `tuios --version` and the command you ran. Remove private text from ledger lines first.

### The description

Fill in the template: the goal, what changes, a flowchart of the path that changed, and the evidence. CI refuses an empty part. The flowchart is only for `feat`, `fix`, `perf` and `refactor`.

### A fix proves itself

For a `fix:` title, CI runs your tests in `tests/` on the code before the change. They must build there, and one must fail. Try it first:

```sh
scripts/fails-before.sh origin/main
```

When no such test is possible, write `No failing test: REASON` on a line of its own in the description. The check then passes with a warning, and the reviewer judges the reason.

## Private text

```sh
scripts/check-private.sh
```

It refuses home folder paths and email addresses. To refuse your own words too, such as your employer or a customer, list them one per line in `~/.config/oh-my-tuios/private-words`. That file stays on your machine.

## Screenshots

```sh
scripts/screenshots.sh
```

It draws `docs/images` again. It needs tuios and JetBrainsMono Nerd Font, uses a temporary home, and reads nothing of yours. Look at every picture before you commit it.

## Release

[release-plz](https://release-plz.dev) keeps a pull request named `chore: release vX.Y.Z` open, with the next version and its changelog.

1. Open it and press **Approve workflows to run**, because GitHub does not start checks for a bot by itself.
2. Correct the changelog there if you want. Do it last: when another pull request is merged, release-plz writes a new one.
3. Merge it. The workflow tags the commit, builds the programs, publishes the release and updates the Homebrew formula.

If a job fails, for example because no macOS runner was free, use **Re-run failed jobs**. The release stays a draft until every program is there.
