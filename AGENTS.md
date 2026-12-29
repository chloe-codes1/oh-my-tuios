# Working in this repository

`omt` sets up tuios and keeps a ledger of requests to coding agents. Read [docs/architecture.md](docs/architecture.md) first.

```sh
cargo test
cargo clippy --all-targets -- -D warnings
cargo fmt --check
scripts/check-private.sh
```

## Rules

- Never run `omt install`, `uninstall`, `spin`, `reap --close` or `boss` against the real home folder to test a change. Use `tests/cli/home.rs`, or set `HOME` to a temporary folder.
- Ledgers from older versions must keep working. Do not rename or remove an event field.
- Only `src/ledger/store.rs` opens the ledger. Only `src/tuios.rs` runs tuios. Only `src/setup/files.rs` changes a user's files.
- Write a rule about requests in `src/ledger/decide.rs`, not in a command.
- A behavior change comes with a test that fails without it. Test through the command when you can. For a fix, `scripts/fails-before.sh origin/main` proves it, and CI runs it too.
- Work on a branch and open a pull request. Its title is the changelog line. Fill in every part of the template: the goal, what changes, a flowchart of the path that changed, and the evidence. Do not edit `CHANGELOG.md` or the version. Only a person adds the `automerge` label.
- Comment only a reason that the code cannot show.
- In `assets/`, write `{{USER}}` and `{{LANGUAGE}}` instead of a name or a language.
- No real names, companies, paths, requests or screenshots. `scripts/screenshots.sh` draws the pictures from made-up data.
