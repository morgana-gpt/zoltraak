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
in `src/programs/evm/witness/`. Its `message::generate` entrypoint runs supported
opcode and service conformations, handles ordinary rollback and failure, closes
declarations, and replays the complete typed message plan before returning a
witness. Unsupported domains return an error. The normal Rust library and the
126-module concrete Lean library compile with this source enabled.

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
root to the header. This is a functional execution gate. Connecting its state
openings to component witness generation remains unfinished; native replay
alone does not establish a component witness or an RCS block proof.

The integrated block-input command has closed component witnesses for the
first two transactions of that actual Osaka input using the current full
standard library. Remaining transactions are being processed and unsupported
service/scheduling paths are being repaired as encountered.

The main backend is the original single tiling with Rs64. Chiplet, secondary
tiling and prover-tuning experiments are parked. Old benchmark results are
historical evidence and do not establish generic Osaka coverage.

The current standard compiled library has 986 component definitions, or 1,000
with the fixed public-boundary transport. Counting each source definition once,
it contains 996,030 Boolean R1CS rows and 5,747,365 nonzero A/B/C entries:
5,213,543 variable entries and 533,822 constant-column entries. There are no
native-field R1CS rows. The component count includes one distinguished Keccak
and one Mul256 component; their internal circuits are not expanded into these
Boolean totals. These are static program totals, before visits or lane padding.
The raw standard export SHA256 is
`d0c19901e47697a2e63772116b761bc4af38fff1395943deb3e1a341eee16654`.

Completion requires:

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
