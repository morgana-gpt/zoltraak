#!/bin/zsh
set -euo pipefail
cd "${0:A:h}"
python3 parse.py
for f in *.sh; do zsh -n "$f"; done
shasum -a 256 target/release/{boolean,flock_boolean,hybrid,ram} configs/*.toml *.py *.sh src/*.rs src/bin/*.rs Cargo.toml Cargo.lock *.csv raw/*.json raw/*.err >raw/sha256.txt
shasum -a 256 -c raw/sha256.txt >raw/checked.log
