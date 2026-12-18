# Actual transaction-0 code loading and execution entry

The original component kernels now generate the real entry of transaction 0
in Ethereum block 18,884,864. The existing scanner and Keccak coordinator load
the actual 16,660-byte target code and compute its JUMPDEST bitmap. Root
admission, the code catalogue, positive value transfer, frame initialization
and code launch use their existing components.

The first six executed opcode bodies are PUSH20 → ORIGIN → EQ → PUSH2 →
JUMPI → JUMPDEST. Their generated control, gas and every live stack word
match the actual trace before and after each body. The jump is taken from
host PC 26 to PC 58 using the generated bitmap. Final control selects
CALLDATASIZE, with internal PC 60, gas 126,795, stack height 0 and paid memory 0.
Internal PC points to the byte after the selected opcode; host PC points to
the selected opcode itself. Actual generated clocks advance from 658 to 664.

This is an **open witness fragment**. It does not authenticate the account trie,
finish the transaction, close a MessageClaim, or construct a proof. Its 790
component visits across 29 active definitions include the code/root prelude
and six opcode bodies. They are not a whole-block occupancy sample. The 44
remaining packet rows are explicitly open obligations, including account,
journal, root and continuation work; they are not accepted private endpoints.

The ledger reads exact generated RAM histories. Stack initialization comes
from the real scratch demand and declaration coordinator. Popped stack cells
retain their old values and timestamps. Equal inactive read/write pairs have
no history effect; in particular, the inactive zero tail does not replace the
actual partial code word. Scanner, environment and scratch declarations are
regenerated with actual final timestamps. Replaying their retained recipes
produces identical opcode body frames, and all local equations pass.

One attached driver compilation and generation run passed with four workers
and a 24 GiB cap. Session 72177 exited with code 0 and was reaped. This is not a
timing benchmark. The core library remains the checked source
`40975fb1eab0be883f924073c25b926482462bd1`; the driver source is
`3e08a940eec1c3546a5378f2167197211afd1d99`.

[Summary and six resource audits](summary.json) and [source/input/runtime provenance](manifest.json)
pin the generated artifacts. Full frames, recipes and report remain outside
Git in `/home/codex/work/evm-message-proof-artifacts/block-path/tx0-entry-v1`.
Run `tx0_prefix_run.py` with the pinned bundle, parent facts, phase boundaries,
full transaction-0 trace and resource sidecar to reproduce this checkpoint.
