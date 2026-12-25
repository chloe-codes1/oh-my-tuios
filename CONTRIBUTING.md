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
- CI runs the tests, `cargo fmt --check`, `cargo clippy` with warnings as errors, and the private text check.
- Commit messages follow [Conventional Commits](https://www.conventionalcommits.org): `fix(board): keep snoozed decisions visible`. One commit, one reason.
- Add user-visible changes to `CHANGELOG.md`.

In a bug report, include the output of `omt doctor`, `tuios --version` and the command you ran. Remove private text from ledger lines first.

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

1. Set the version in `Cargo.toml`, and move the entries in `CHANGELOG.md` under it.
2. Tag the commit `vX.Y.Z` and push the tag. The release workflow builds the programs and attaches `omt.rb`.
3. Copy `omt.rb` to `Formula/` in the `homebrew-tap` repository.
