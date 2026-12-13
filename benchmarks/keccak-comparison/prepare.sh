#!/bin/zsh
set -euo pipefail
cd "${0:A:h}"
F=${FLOCK_CHECKOUT:-$HOME/.cargo/git/checkouts/flock-4487d88407b3b86b/d5050a6}
rev=d5050a6baaccec3270c0609dd74c9f8d75dd5f24
[[ $(git -C "$F" rev-parse HEAD) == "$rev" ]]
mkdir -p target/upstream raw configs
# The Fast TOMLs are compile-time include_str! inputs. Isolate them from the checkout.
git -C "$F" archive "$rev" Cargo.toml crates LICENSE-APACHE LICENSE-MIT | tar -xf - -C target/upstream
python3 extract_encoder.py "$F"
