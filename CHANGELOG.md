# Changelog

The format follows [Keep a Changelog](https://keepachangelog.com/en/1.1.0/), and versions follow [Semantic Versioning](https://semver.org).

## [Unreleased]

## [0.1.5](https://github.com/chloe-codes1/oh-my-tuios/compare/v0.1.4...v0.1.5) - 2026-12-29

### Fixed

- keep the reason when a request does not reach its agent ([#14](https://github.com/chloe-codes1/oh-my-tuios/pull/14))

## [0.1.4](https://github.com/chloe-codes1/oh-my-tuios/compare/v0.1.3...v0.1.4) - 2026-12-29

### Added

- put a decision in your Inbox at once, and wake the agent with your answer ([#12](https://github.com/chloe-codes1/oh-my-tuios/pull/12))

### Fixed

- do not break a Codex config that has a line in brackets inside a longer value ([#10](https://github.com/chloe-codes1/oh-my-tuios/pull/10))

## [0.1.3](https://github.com/chloe-codes1/oh-my-tuios/compare/v0.1.2...v0.1.3) - 2026-12-29

### Added

- `omt board` lists the agents that work on no request. Press `a` on the board to register one. ([#5](https://github.com/chloe-codes1/oh-my-tuios/pull/5))
- `omt prime boss` and `omt prime ID` print the rules for that role together with the current state, so an agent begins with one command. ([#5](https://github.com/chloe-codes1/oh-my-tuios/pull/5))
- `omt spin --ask TEXT` registers a request and starts it. `omt request add` takes `--session` and `--pane` to name the owner at once. ([#5](https://github.com/chloe-codes1/oh-my-tuios/pull/5))

### Changed

- The boss reads a third of what it read before. The details are in `boss-reference.md`, for when it needs them. ([#5](https://github.com/chloe-codes1/oh-my-tuios/pull/5))
- Errors about a request, a result or a step name the ones that exist, or the command that comes first. Every option of `omt request` is explained. ([#5](https://github.com/chloe-codes1/oh-my-tuios/pull/5))

### Fixed

- `omt install` turns the Codex update check off, also when only a table in `~/.codex/config.toml` has that key. ([#8](https://github.com/chloe-codes1/oh-my-tuios/pull/8))

## [0.1.2] - 2026-12-28

### Added

- `omt install --pr-watch` tells the boss when a pull request on GitHub needs you: a new comment or review on yours, or a request for your review. It only reads.

### Fixed

- OpenCode gets its first instructions when it starts, as a boss or as a worker. They were typed into it, and were sometimes lost.
- `omt spin` checks that the agent begins to work, and says so when it does not. This needs the `agents` module.
- A Claude boss or worker reads its instructions in `~/.config/oh-my-tuios` and its brief without asking. It still asks before it changes them.
- `omt setup` no longer stops on a second question from Homebrew. With `--yes` it had stopped for good.
- An agent that `omt setup` has just installed gets its tuios integration. It had failed for every agent but Claude Code, so tuios could not see when they rest. If you set up a new Mac before, run `omt install`.
- `omt uninstall` leaves no empty skill folders.
- `omt spin` records the pane when tuios opened it but could not deliver the brief. The pane had no owner, and a retry opened a second one.
- `omt setup` tells you to run `claude` once. With only `claude auth login`, the boss stopped at the first questions of Claude Code.
- Settings that Codex adds to `~/.codex/config.toml` are kept. On a new Mac they could end up inside the block of `omt`, and the next `omt install` or `omt uninstall` removed them.

## [0.1.1] - 2026-12-25

### Changed

- The boss looks for results in the ledger, because tuios mail can be lost, and knows how to move a pane to another session.
- The working rules ask for a second opinion on a plan, a mark on every guess, and a translation of drafts that others will read.
- The configuration guide shows how to choose a Codex model.
- A release asks for one macOS runner instead of three, and the GitHub actions and `plist` are up to date.

### Removed

- The Korean README. It had fallen behind the English one.

### Fixed

- The working rules now use your name and language.

## [0.1.0] - 2026-12-16

### Added

- `omt setup`, `install`, `doctor`, `boss` and `uninstall`.
- `look`: theme, layout and sidebar for tuios.
- `keys`: tmux keys on `ctrl+a` with vim movement and a boss popup.
- `shell`: PATH setup and a tuios function that hides Warp variables.
- `agents`: tuios integration and the `capture`, `handoff`, `review-change` and `tuios-doctor` skills.
- `boss`: request ledger, delegation, live board, digest and pane report, with the `spin`, `here`, `done` and `adopt` skills.
- `plugins`, `rules` and `guards`, which are added only when you ask for them.
- Claude Code, Codex, OpenCode, Cursor CLI, Copilot CLI and Pi as the boss or as workers, and `omt spin --agent` for one request.
- A page that an agent can follow to install everything.
- `--boss-command`, so that the boss can start with the permissions you choose.
- `omt request cancel` closes a request that nobody needs any more.
- `omt uninstall MODULE` removes one module.
- One program, `omt`, for Homebrew and cargo.
