# Admitted nested-message benchmarks

`nested-success.json` and `nested-revert.json` are explicit witness recipes for
one admitted message with a nested CALL, authenticated storage and fixed public
roots/output/gas. The public claim is part of each recipe and is checked against
the complete generated execution. These files exercise the maintained recipe
executor; they do not schedule arbitrary bytecode or perform signed-transaction
admission.

The measured [optimization snapshot](../../IRs/Concrete-finalization-pass.md)
uses compiler `9515ee3ea61619cbe1116f724e52070f347d6a35`. Later program changes
can change IDs and measurements. Recipes resolve components by name and rebuild
their physical frames.

From the repository root, prepare the exported circuit library on disk:

```sh
cd ZoltraakEVM
lake build export-evm-circuits
mkdir -p .lake/benchmarks
.lake/build/bin/export-evm-circuits .lake/benchmarks/circuits.json
cd ..
cargo build --locked --manifest-path tools/evm-components/Cargo.toml
```

Regenerate both complete witnesses and check all local equations and resource
boundaries in one compilation:

```sh
tools/evm-components/target/debug/evm-components \
  ZoltraakEVM/.lake/benchmarks/circuits.json replay-message \
  benchmarks/evm/nested-success.json ZoltraakEVM/.lake/benchmarks/success-witness.json \
  benchmarks/evm/nested-revert.json ZoltraakEVM/.lake/benchmarks/revert-witness.json
```

Generate actual native proofs serially:

```sh
EVM_MESSAGE_PROOF_TRACE=1 cargo run --locked --release \
  --manifest-path tools/evm-message-proof/Cargo.toml -- prove \
  ZoltraakEVM/.lake/benchmarks/circuits.json \
  ZoltraakEVM/.lake/benchmarks/success-witness.json \
  ZoltraakEVM/.lake/benchmarks/success-proof
EVM_MESSAGE_PROOF_TRACE=1 cargo run --locked --release \
  --manifest-path tools/evm-message-proof/Cargo.toml -- prove \
  ZoltraakEVM/.lake/benchmarks/circuits.json \
  ZoltraakEVM/.lake/benchmarks/revert-witness.json \
  ZoltraakEVM/.lake/benchmarks/revert-proof
```

For a separate verification invocation, extract the fixed claim from the recipe
and pass it to `verify`, independently of the generated witness and proof:

```sh
python3 - <<'PY'
import json
from pathlib import Path
for name in ['success', 'revert']:
    recipe = json.loads(Path(f'benchmarks/evm/nested-{name}.json').read_text())
    Path(f'ZoltraakEVM/.lake/benchmarks/{name}-claim.json').write_text(
        json.dumps(recipe['claim']) + '\n')
PY
cargo run --locked --release --manifest-path tools/evm-message-proof/Cargo.toml -- \
  verify ZoltraakEVM/.lake/benchmarks/circuits.json \
  ZoltraakEVM/.lake/benchmarks/success-claim.json \
  ZoltraakEVM/.lake/benchmarks/success-proof
cargo run --locked --release --manifest-path tools/evm-message-proof/Cargo.toml -- \
  verify ZoltraakEVM/.lake/benchmarks/circuits.json \
  ZoltraakEVM/.lake/benchmarks/revert-claim.json \
  ZoltraakEVM/.lake/benchmarks/revert-proof
```

Source exports, witness frames, binaries and proof artifacts remain untracked
under `.lake`; the versioned recipes supply the reproducible workload.
