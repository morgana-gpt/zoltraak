#!/bin/sh
# Opt-in reference check. No dependency edge from the default project.
set -eu
here=$(CDPATH= cd -- "$(dirname -- "$0")" && pwd)
root=$(dirname "$here")
pin=0f94f095e23802f6f9b0f09d276c642e31e2bb94
ref="$here/.cache/jaune-$pin"
mkdir -p "$here/.cache"
if [ ! -d "$ref" ]; then
  tmp=$(mktemp -d "$here/.cache/prepare.XXXXXXXX")
  trap 'rm -rf "$tmp"' EXIT
  git -C "$tmp" init -q
  git -C "$tmp" fetch -q --depth=1 https://github.com/skbaek/jaune.git "$pin"
  git -C "$tmp" checkout -q --detach "$pin"
  git -C "$tmp" apply --unidiff-zero "$here/lean436.patch"
  cp "$here/jaune-manifest.json" "$tmp/lake-manifest.json"
  mv "$tmp" "$ref"
  trap - EXIT
fi
cd "$ref"
test "$(git rev-parse HEAD)" = "$pin"
git diff --full-index -U0 HEAD -- Jaune lakefile.lean lean-toolchain | cmp - "$here/lean436.patch"
cmp lake-manifest.json "$here/jaune-manifest.json"
cmp lean-toolchain "$root/lean-toolchain"
export LEAN_NUM_THREADS=${LEAN_NUM_THREADS:-4}
lake exe cache get Mathlib.Data.Nat.Basic Mathlib.Data.List.Lemmas \
  Mathlib.Data.List.TakeDrop Mathlib.Data.List.TakeWhile Mathlib.Data.UInt \
  Mathlib.Tactic.NormNum Mathlib.Data.List.Chain
lake build +Jaune:olean
deps=$(lake env printenv LEAN_PATH)
cd "$root"
lake build ZkEvm.ReadAgreement ZkEvm.EVM
LEAN_PATH="$root/.lake/build/lib/lean:$deps" lean Reference/JauneBridge.lean
LEAN_PATH="$root/.lake/build/lib/lean:$deps" lean Reference/Primitives.lean
