# Contributing

Bug reports and small, focused pull requests are welcome. For a larger change, open an issue first.

```sh
git clone https://github.com/chloe-codes1/oh-my-tuios
cd oh-my-tuios
python3 -B -m unittest discover -s tests
```

The tests never touch your ledger, your home folder or a running tuios.

- Python 3.9 and the standard library only.
- Only `boss-request` reads or writes the ledger. Existing ledgers must keep working.
- A behavior change comes with a test that fails without it.
- Defaults live in `modules/boss/bin/bossconfig.py` and nowhere else.
- Change a user's files only through `oh_my_tuios/files.py`, so that `omt uninstall` can undo it.
- In rules and skills, write `{{USER}}` and `{{LANGUAGE}}` instead of a name or language.
- Commit messages follow [Conventional Commits](https://www.conventionalcommits.org): `fix(view): keep snoozed decisions visible`. One commit, one reason.
- Add user-visible changes to `CHANGELOG.md`.

In a bug report, include the output of `omt doctor`, `tuios --version` and the command you ran. Remove private text from ledger lines first.
