#!/bin/bash
# Prints the files of a change that only a person may merge: CI, releases, dependencies, what a build runs by itself,
# the commands to install, and what agents may do or are told to do. person-only.sh < FILE-NAMES
set -euo pipefail
grep -E \
  -e '(^|/)\.' \
  -e '(^|/)(AGENTS|CLAUDE)\.md$' \
  -e '(^|/)(Cargo\.(toml|lock)|build\.rs|rust-toolchain(\.toml)?)$' \
  -e '^(scripts|src/setup|assets/(agents|boss|rules))/' \
  -e '^src/config\.rs$' \
  -e '^(README|SECURITY|docs/install-with-an-agent)\.md$' \
  -e '^release-plz\.toml$' || [ $? = 1 ]
