#!/bin/sh
# Use a prepared Lean model checkout, or an existing LEAN_PATH containing
# the compiled RCSModel.AbstractPermCS module and its dependencies.
set -eu
root=$(CDPATH= cd -- "$(dirname -- "$0")" && pwd)
if [ "$#" -eq 1 ]; then
  upstream=$(CDPATH= cd -- "$1" && pwd)
  cd "$upstream"
  lake build RCSModel.AbstractPermCS
  deps=$(lake env printenv LEAN_PATH)
elif [ "$#" -eq 0 ] && [ -n "${LEAN_PATH:-}" ]; then
  deps=$LEAN_PATH
else
  echo 'Usage: sh check-adapter.sh /path/to/zoltraak/lean_model' >&2
  exit 2
fi
cd "$root"
lake build
out="$root/.lake/adapter"
mkdir -p "$out/Integration"
export LEAN_PATH="$out:$root/.lake/build/lib/lean:$deps"
for module in PermCS Visits Projection Application Evm Hierarchy Lowering Backend Scalar Roots Fixed; do
  echo "Checking Integration.$module"
  lean -o "$out/Integration/$module.olean" "Integration/$module.lean"
done
lean Integration/Audit.lean
