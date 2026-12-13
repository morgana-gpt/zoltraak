#!/bin/zsh
set -euo pipefail
cd "${0:A:h}"
mkdir -p raw ../target
H=../target/hashcaster2
REV=f52c8ef51f7245d82203695557d843d87144090f
if [[ ! -d $H/.git ]]; then
    git clone https://github.com/levs57/hashcaster2.git "$H"
    git -C "$H" checkout --detach "$REV"
fi
[[ $(git -C "$H" rev-parse HEAD) == "$REV" ]]
[[ $(git -C "$H" remote get-url origin) == https://github.com/levs57/hashcaster2.git ]]
[[ -z $(git -C "$H" status --porcelain) ]]
unset RUSTFLAGS CARGO_ENCODED_RUSTFLAGS
cargo build --release --offline --locked
cargo tree --locked --offline >raw/dependencies.txt
rustc -vV >raw/compiler.txt
rustc --print cfg >>raw/compiler.txt
git -C "$H" log -1 --format='%H %ci %s' >raw/revision.txt
shasum -a 256 target/release/hashcaster2-measure ../target/release/flock "$H"/examples/main_protocol.rs "$H"/src/**/*.rs src/main.rs ../src/lib.rs ../configs/*.toml >raw/sha256.txt
