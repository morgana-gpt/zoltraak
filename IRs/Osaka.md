# Osaka EVM implementation

The required interface is one signed block plus its state witness, rooted at
its parent header. A new block must require new input data, not source edits.
The result must be a complete component witness and a proof whose verification
checks the block's execution commitments.

The current run is limited to completing user-transaction witness generation
for the benchmark block and measuring the original single-tiling Rs64 prover
at four and 24 threads. Independent fee/header/system proof binding is outside
this run; the execution benchmark does not claim complete block acceptance.

The current implementation does not yet provide that complete interface.
Concrete opcode/resource circuits, component execution, message-witness
validation and one-key message aggregation already exist. Reusable resource
tracking, input gathering, root entry and service-phase orchestration now live
in `src/programs/evm/witness/`. Its canonical `Generator::generate_deferred` entrypoint runs supported
opcode and service conformations, handles ordinary rollback and failure, closes
declarations, and replays the complete typed message plan before returning a
witness. Unsupported domains return an error. The normal Rust library and the
127-module concrete Lean library compile with this source enabled.

The extracted runner has regenerated three previously working messages:
contract execution, a message containing an ECRECOVER call, and empty-code
entry. Each has the same program key and exact public claim as before; the
ECRECOVER receipt also matches exactly. All opcode and service visit counts
match. Only scratch declaration counts differ in the first two messages;
the empty-code message has identical component counts. This checks runner
extraction, not complete Osaka block support.

`tools/evm/` accepts canonical signed-block RLP and an execution witness
containing state nodes, code and linked ancestor headers. Its native execution
frontend has executed all 532 transactions of Osaka block 26,235,159 from that
input, matching gas, receipts, logs, requests and the reconstructed final state
root to the header. Authenticated state openings are connected to the
component generator through deferred trie providers. Native replay alone
does not establish a component witness or an RCS block proof.

The preceding continuous witness run closed the first 17 messages before
encountering an unchanged extension frontier whose child preimage was not
needed for the selected keys. The corrected frontier closes that original
transaction 17 through the complete message generator. Complete-message gates
also pass for CREATE2 with constructor SELFDESTRUCT, preexisting-contract
SELFDESTRUCT, unaligned ECRECOVER and point evaluation. A resource-boundary
audit found and repaired an EXP extraction error: entry, arithmetic and resume
must form one complete RAM transition. The audit also repaired the existing
Keccak fault continuation and removed debug-capture prerequisites from root
admission. Transient keys requested during execution now extend the existing
declaration group through an explicit final-state lookup. These generator
changes preserve the circuit library. The complete 532-message run is in
progress; independently allocated gate outputs are never used as a block
witness. Circuit-to-Osaka semantic equivalence remains unproved.

The main backend is the original single tiling with Rs64. Chiplet, secondary
tiling and prover-tuning experiments are parked. Old benchmark results are
historical evidence and do not establish generic Osaka coverage.

The current standard compiled library has 996 component definitions, or 1,012
with the fixed public-boundary transport. Counting each source definition once,
it contains 1,003,602 Boolean R1CS rows and 5,777,563 nonzero A/B/C entries:
5,238,809 variable entries and 538,754 constant-column entries. There are no
native-field R1CS rows. The component count includes one distinguished Keccak
and one Mul256 component; their internal circuits are not expanded into these
Boolean totals. These are static program totals, before visits or lane padding.
The raw standard export SHA256 is
`a7e4e11737ccbbbc4efa7d9a2e4642b7f2acf4bc446d11c66511cbecc8b0ff73`.

The full block-validation interface requires the following work. The present
run covers witness generation and its execution benchmark only.

1. Canonical signed transactions and block context, authenticated state/code
   and ancestors, and a generic witness-generation entrypoint.
2. Complete call, return, failure, rollback, creation and lifecycle scheduling;
   concrete histories and owned resources must close without guessed defaults.
3. All Osaka opcode and native-service paths, including their gas and failure
   behavior. A registry entry or authored body alone is not completed support.
4. Transaction admission/authorization, gas and fee settlement, ordered system
   calls, requests and withdrawals, and matching receipt/state/header roots.
5. Actual complete block-witness generation and proof verification. Benchmark
   that path only after it works; keep witness generation separate from proof
   timings when measuring prover performance.

Revm is an internal execution/advice frontend for witness generation. It adds
no external input requirement. Its derived advice must satisfy the component
constraints; native replay alone is not an RCS block proof.
