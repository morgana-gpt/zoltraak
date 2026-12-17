#!/bin/sh
# Link the exact measured native backend without rebuilding its dependencies.
set -eu
benchmark_dir=$(CDPATH= cd -- "$(dirname -- "$0")" && pwd)
repository_dir=$(CDPATH= cd -- "$benchmark_dir/../.." && pwd)
native_deps=${NATIVE_DEPS:-/home/codex/work/lean-agents/closed-workload-scaling/.local/native-target/release/deps}
benchmark_binary=${KECCAK_BASELINE_BIN:-"$repository_dir/.local/keccak-baseline/keccak-baseline"}
python3 - "$benchmark_dir" "$native_deps" <<'PY'
import hashlib, json, sys
from pathlib import Path
benchmark, dependencies = map(Path, sys.argv[1:])
manifest = json.loads((benchmark / 'native-build-manifest.json').read_text())
library = dependencies / Path(manifest['rcs_rlib']['path']).name
actual = hashlib.sha256(library.read_bytes()).hexdigest()
if actual != manifest['rcs_rlib']['sha256']:
    raise SystemExit('native rlib differs from the measured backend; do not reuse its provenance label')
PY
mkdir -p -- "$(dirname -- "$benchmark_binary")"
exec rustc --edition=2024 -C opt-level=3 -C target-cpu=native \
  "$benchmark_dir/keccak_baseline.rs" \
  -L "dependency=$native_deps" \
  --extern "rcs=$native_deps/librcs-b40a4a6c141aac71.rlib" \
  --extern "serde=$native_deps/libserde-a9a5c9b911a1ce38.rlib" \
  --extern "serde_json=$native_deps/libserde_json-b82b5f58e6e842d8.rlib" \
  --extern "tracing=$native_deps/libtracing-c043eecb5da63947.rlib" \
  --extern "keccak256=$native_deps/libkeccak256-e5582fb0e55b3a9e.rlib" \
  --extern "parallel=$native_deps/libexperimental_parallel-33bb48ff5bbc9159.rlib" \
  --extern "leanvm_verifier=$native_deps/libverifier-1df672ea22ae240d.rlib" \
  --extern "rayon=$native_deps/librayon-649b1e4da63347fb.rlib" \
  -o "$benchmark_binary"
