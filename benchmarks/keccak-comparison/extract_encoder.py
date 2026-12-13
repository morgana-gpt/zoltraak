"""Stage Flock's last single-permutation Keccak circuit in the benchmark build tree."""
from pathlib import Path
from subprocess import check_output
import sys

REPO = Path(sys.argv[1]).resolve()
OUT = Path(__file__).resolve().parent / "target" / "flock-encoder"
OUT.mkdir(parents=True, exist_ok=True)
ENGINE = "d5050a6baaccec3270c0609dd74c9f8d75dd5f24"
# Parent of 0f0d63268e1373c585251e95152b3a6943e2d818, which retired both encoders.
CIRCUIT = "c2d0c2485a54f7b7694e19f4f59730ffde3405cf"
BASE = "crates/flock-prover/src/r1cs_hashes/"


def source(rev, path):
    return check_output(["git", "-C", str(REPO), "show", f"{rev}:{path}"])


# Byte-for-byte original Keccak module, including its lincheck walker and
# generate_witness_batch_major. Its prover/verifier wrappers are unused.
for path in ("LICENSE-MIT", "LICENSE-APACHE", BASE + "keccak.rs"):
    (OUT / Path(path).name).write_bytes(source(CIRCUIT, path))

# Only the shared helpers it references. The current SparseBinaryMatrix uses
# constructors, so use d5050a6's empty_matrix and identity for the setup shell.
old = source(CIRCUIT, BASE + "common.rs").splitlines(keepends=True)
new = source(ENGINE, BASE + "common.rs").splitlines(keepends=True)
helpers = (old[:9] + [b"\n"] + new[232:243] + old[238:448] +
           old[486:505] + old[531:555])
(OUT / "common.rs").write_bytes(b"".join(helpers))
print("Flock encoder", CIRCUIT, "engine", ENGINE, "staged in", OUT)
