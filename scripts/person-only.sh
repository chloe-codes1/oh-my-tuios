#!/bin/bash
# Prints the files of a change that only a person may merge: CI, releases, dependencies,
# and what agents may do or are told to do. person-only.sh < FILE-NAMES
set -euo pipefail
grep -E \
  -e '^(\.github|\.githooks|scripts|src/setup|assets/(agents|boss|rules))/' \
  -e '^src/config\.rs$' \
  -e '^(AGENTS|CLAUDE|SECURITY)\.md$' \
  -e '^(Cargo\.(toml|lock)|release-plz\.toml)$' || [ $? = 1 ]
