# Admitted-message auxiliary histories

This witness coordinator connects the authoritative
[admitted-message packets](Concrete-admitted-message.md) to actual initial
and final resource histories. It uses finite declaration components for
transient storage, warmth, immutable input and indexed block/blob history,
plus the existing environment authorization (channel flag 90) declaration. Opcode accesses remain inline
in their existing components.

## Definition 1. Declaration boundary

The incoming boundary is environment authorization (channel flag 90), all auxiliary 101 facts, and the
actual final histories supplied by execution and later output readers.
The outgoing boundary is the corresponding authenticated initial histories.
Declaration direction is opposite to the execution interface: a declaration
emits an initial record and receives its actual final record.

Message authorization (channel flag 89) is returned in the report's normalized public data
but is not consumed by this coordinator. Actual root entry consumes it.
Together these callers consume the complete normalized public boundary;
an untrusted report cannot replace the verifier's expected context.

No raw 2/6/12/13/14/18/19 endpoint may remain after complete composition.
The standalone coordinator exposes these endpoints so its genuine execution
caller can connect them. It does not manufacture execution, storage proofs
or an accepted root result.

## Definition 2. Three ordered state declarations

Each namespace 12/13/14 consumes its single public header and uses one
private cursor 102. Rows sort strictly by numeric 160-bit owner then slot 256;
namespace 14 has literal slot 0 and sorts by owner alone. The initial cursor
has no previous key. The final cursor is retired by the same anchor.

The coordinator merges all public warm members with its supplied actual
final endpoints. An unused public member still receives its public 1 row
with closing timestamp 0. A supplied final value for a public warm member
must be literal 1. Other warm keys start 0 and end at the actual canonical
bit 0/1; transient keys start 0 and end at their actual 256-bit word value.

Strict order and one cursor prevent a public warm key from also receiving
a cold 0 declaration, including when its unused 1 history cancels at timestamp 0.
No next-key arithmetic is used, so all-ones addresses and slots remain valid.
Private endpoints never define which initial values are public 1.

## Definition 3. Readonly declaration endpoints

Input facts bind exactly the words derived from the authorized immutable
slice. Each history starts at timestamp 0 with the public value and closes
with the same value at its supplied actual final timestamp. Offset and
length remain full 64-bit quantities in the message; input word indices have
59 bits. Boundary padding is fixed by public normalization.

Block 18 facts cover every valid NUMBER-window query, including authoritative
zero values for missing map entries. Blob 19 facts cover the exact blob array.
The same context supplies environment authorization (channel flag 90)'s NUMBER and blob count. Unknown
closing indices, duplicate timestamp entries and private substitutions are
not alternate history authorizations.

Environment 6 has its existing eleven fixed keys and closes at the supplied
timestamps. Unused known histories close at 0. Output hashing may advance
immutable-input histories after execution halts; declaration promises must
include those later reads.

## Definition 4. Maintained job and report

Run `evm-components CIRCUITS.json root-auxiliary JOB.json`.
The API is `root_auxiliary::{execute,execute_json}`.

| Job field | Meaning |
|---|---|
| `admission` | The authoritative literal `AdmittedMessage` |
| `state` | Actual closing `{namespace,owner3,key4,timestamp,value4}` endpoints for 12/13/14 |
| `input_timestamps` | Actual `{index,timestamp}` closures for authorized input words |
| `history_timestamps` | Actual `{namespace,index4,timestamp}` closures for 18/19 |
| `environment_timestamps` | Eleven actual closing stamps in environment authorization (channel flag 90) order |

All four closing collections default to empty/zero. Public warm members
and known readonly words omitted from those collections remain declared
with unchanged timestamp 0. A genuinely touched key must supply its actual
endpoint for complete permutation closure. Duplicate keys, noncanonical
addresses/bits, nonzero account-warm slots and unknown readonly indices reject.

`RootAuxiliaryExecution` contains actual component frames and a report.
The report exposes normalized `public`, `histories_before`, `histories_after`
and `component_visits`; `initial_boundary`, `final_boundary`, `validate`
and `report_json` provide the exact scoped interface. No private 102 cursor
or partially consumed 101 fact escapes that interface.

The implementation is [root_auxiliary.rs](../src/programs/evm/root_auxiliary.rs).
The public-data normalizer is
[admitted_message.rs](../src/programs/evm/admitted_message.rs).

## Definition 5. Refinement and remaining scope

Under the documented single-provider ownership, a closed execution with
these declarations starts transient keys at 0, warm keys at exactly the
authoritative set-membership bits, and known readonly histories at their
literal public values. It cannot change a known value or omit/duplicate a
public warm member while retaining the same expected packets and exact
message matching. Conversely, finite valid histories have the sorted
declaration witness when keys are unique and closing stamps are correct.

These are refinement targets for the later proof phase, not new baseline
circuit proofs. Transaction/prelude validation and any compressed-context
commitment opening retain their explicit upstream/client obligations.
Persistent account/storage histories use their existing trie authentication;
the auxiliary coordinator does not replace those proofs.

## Definition 6. Complete literal-context composition

A concrete admitted CALL to identity address 4, with input `abc` at byte
offset 31, composes actual root setup/entry, execution, settlement,
public output hashing, account cleanup, public old/new account roots,
and all auxiliary declarations. The public context contains 19 initially
warm accounts and two warm slots, including unused members that must still
consume their authoritative facts.

The complete trace has 85 visits and three distinguished Keccak-f visits.
Its only incoming packets are 89/90/101, the public root claim 100 and the
genuine allocator. Its only outgoing packets are the independently fixed
summary 95 and advanced allocator. No raw state, input, environment, journal,
control or declaration endpoint remains. The root state preserves an
untouched caller leaf; only the native target's actually used metadata and
lifecycle are authenticated. The temporary harness does not add an unused
balance-field opening or account decoder.

Twelve altered-boundary cases reject, including changed input bytes,
public environment/root, warm members/slot keys, omitted or duplicated facts,
and a changed output hash. This is one actual accepted finite witness,
not a general EVM refinement theorem or compressed-input commitment proof.
Evidence is `/tmp/evm-root-auxiliary-composed-report.json`.

## Definition 7. Complete bytecode and storage composition

A second complete message executes 188 bytes of ordinary code. It performs
TSTORE/TLOAD, a cold SSTORE 5→9 and warm SLOAD at the all-ones slot key,
BALANCE at the all-ones address, block/blob history queries and a calldata
load near the 64-bit input endpoint, then STOP. The original gas budget is
1,000,000; the exact 8024-gas charge leaves 991976, refund 0 and empty output/logs.

The fixed initial world contains caller 456, the code-bearing target 777 and
the queried all-ones account. Only target 777's persistent slot changes.
Actual code loading and native hashing authenticate its 188-byte image;
the genuine manifest history advances 0→1→2 through the two account readers.
The actual account terminal delegates the exact storage work to its real
storage traversal, binding original 5 and final 9 to the fixed old/new roots.
The untouched caller remains a frontier rather than an unnecessary account
decode or balance-field opening.

The complete witness has 285 visits,222,031 Boolean rows,1,511,151 terms
and twelve distinguished Keccak-f visits. Six short PUSH instructions use
their direct within-word conformation, saving 22,830 rows at the same visit
count; five long/crossing pushes use their generic conformation. This is a
witness implementation choice, without a new source or protocol primitive.

The 35 incoming packets are normalized 89/90/101, the independently fixed
public root claim 100 and allocator 10700. The two outputs are the fixed 95
summary and allocator 10709. No code, manifest, state, cache, journal, count,
settled result or other raw resource endpoint remains open.

Six changed public-boundary cases and three corrupted account/manifest/
storage API cases reject. The report and reproducible inputs are
`/tmp/evm-self-storage-root-report.json` and its uniquely prefixed artifact
bundle, indexed by `evm-self-storage-root-artifacts.json`. This concrete
execution does not supply the deferred general refinement proof or a
compressed-context opening.
