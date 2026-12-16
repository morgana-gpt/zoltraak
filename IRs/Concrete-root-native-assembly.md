# Closed admitted root SHA-256, RIPEMD-160 and BLAKE2F messages

## Definition 1. Level and complete boundary

These are actual finite PermCS executions of the concrete library. A
**component** is its matrix and ports; a **visit** is an instance in an
execution. No component or protocol was added for these assemblies. The
source catalogue is published at `0fb0516220c8243399b0e37ca4ec20a04d3af97c`:
922 physical components, including 887 Lean definitions and 35 Rust definitions.

An **admitted message** here is a depth-zero, nonstatic CALL after transaction
nonce/authorization/warm-set preparation. Its before-state root is AFTER that
prelude. The message itself owns target/value effects and starts its journal
at zero. Gas is below 2³² and nonempty input has checked full-64-bit geometry.
These are literal public/owned context inputs; this assembly does not open a
compressed input commitment, validate a transaction or charge transaction fees.
Those remain explicit enclosing obligations.

Each execution has only these incoming packets:

- `89`: the authoritative admitted message;
- `90`: its authoritative environment;
- `101`: its literal input words, three auxiliary headers, public warm members
  and complete valid block/blob histories;
- `100`: independently fixed before/after world roots;
- `27`: the global fresh-owner allocator.

The only outgoing packets are the independently fixed public summary `95`
and advanced allocator `27`. There are no log events in these cases, hence
no `96`. No raw account/storage/input/RAM/ROM/cold/journal/manifest history,
private continuation, settled-result or log-count endpoint survives. Every
local matrix and the full multiset of actual port messages is checked.

## Definition 2. Account state and independent claims

The caller is address 456 with nonce 1, balance 1000, empty storage and empty
code. The recipient is native address 2, 3 or 9 with nonce 1, balance 100,
empty storage and actual one-byte code `00`. Each admitted value is 7.
A genuine initial code-catalogue job allocates an image, scans it, hashes
its byte and declares its positive-size code manifest. No initial code hash
or manifest is supplied as an unproved private authenticator.

The recipient's stored code is intentional: [original-native priority](https://github.com/morgana-gpt/zoltraak/blob/0fb0516220c8243399b0e37ca4ec20a04d3af97c/ZoltraakEVM/ZkEvm/Circuit/RootCallResolution.lean#L21-L75)
selects the native implementation while the real account metadata/hash/code
identity remains authenticated. The catalogue consumes its linear completion
before execution. Its namespace 7 positive-size manifest has actual account
reads 0→1→2; its declaration promises timestamp 2. Namespace 7/key-0 code
properties are separate records and close at their actual final timestamps.

On success the world balances become 993 and 107. On failure, the actual
[two balance journal entries](https://github.com/morgana-gpt/zoltraak/blob/0fb0516220c8243399b0e37ca4ec20a04d3af97c/ZoltraakEVM/ZkEvm/Circuit/RootCallEffects.lean#L45-L98)
are undone, restoring 1000 and 100. Both accounts survive; all lifecycle bits
remain zero and storage roots stay empty. Paired account traversal binds the
actual final balance/metadata records, decoded initial/final account leaves,
address hashes and code manifest. Sender metadata/code are omitted fields
and therefore derive from its authenticated old account, not free hints.

Python canonical RLP and a secure HexaryTrie independently fix the roots.
They are supplied as packet `100` and matched by actual `root_state_selected`
and the actual hash/header/parser/cached-value/account components.

| Native address | Before root | Successful after root |
| --- | --- | --- |
| 2 | `039b7a1c77a3377584d93f955b9b6a0040919eefbd129158b40377ae3e1f30e7` | `7396563a7b9410969674ce303de0ac5a73c68c3641a7ebd7fc386430dfac505a` |
| 3 | `a422cedf3dbf10a8bd5ba5489e173f80d7f0f4122fcb3619ce5bf29a369dfd22` | `dead2111f18412d0c324ac40b9ca041211091d2024ea530f56a3dac436a60dfa` |
| 9 | `b3e2a663d5ebbecef7d16a13ee907cf549e1200b1b050348730477e0c278b492` | `ae12624146ceaec4830801bcbd019bc1207a2bdc4f5a54db10bbf36e1a5d6dd7` |

Each failure's after root is exactly its corresponding before root.

## Definition 3. Literal inputs and independently fixed outputs

SHA-256 input has 73 bytes, byte i=(29i+17) mod 256, at byte offset 2⁴⁰+31.
It crosses full blocks and source-word boundaries without a child/RAM-width
restriction. RIPEMD-160 input has 56 bytes, byte i=(13i+29) mod 256, at offset
31; its padding needs a second block. BLAKE2F input is the standard 213-byte
compression encoding with 12 rounds, BLAKE2b-512 parameterized IV, message
`abc` padded to 128 bytes, byte counter 3 and final channel flag 1, at offset 31.

Expected bytes are fixed with independent `hashlib.sha256`,
`hashlib.new('ripemd160',...)` and `hashlib.blake2b(b'abc')`. RIPEMD's
20-byte digest has 12 leading zero bytes in its 32-byte EVM answer.

| Case | Exact successful returned bytes, hexadecimal |
| --- | --- |
| SHA-256 | `b1d0d41a18359c0c7528f3efd6f360b127e423a26ea57455f1cb0b357b1a021e` |
| RIPEMD-160 | `00000000000000000000000012bd27a74ae93c6c7c1817804cd1c5c796c61c6d` |
| BLAKE2F | `ba80a53f981c4d0d6a2797b69f12f6e94c212f14685ac4b74b12bb6fdbffa2d17d87c5392aab792dc252d5de4533cc9518d38aa8dbf1925ab92386edd4009923` |

The public claim `95` contains Keccak of these actual returned bytes,
not the native digest reinterpreted as a Keccak value. Expected status,
unused gas, refund 0, output size and zero log count are fixed before calling
the [public binder](https://github.com/morgana-gpt/zoltraak/blob/0fb0516220c8243399b0e37ca4ec20a04d3af97c/src/programs/evm/root_public.rs#L188-L225).
Every failure returns status 2, gas 0 and an empty output with Keccak(empty).

The literal environment has NUMBER 2, the complete valid block-number
window 0/1 (including an explicit default-zero entry), and one blob hash.
All warm accounts and all three auxiliary headers are consumed, including
unused public members. Input providers are distinct and globally separate
from the fresh frame/code/trie owners. Public `89`, `90` and `101` derive
from the same authoritative literal context, not independent private hints.

## Definition 4. Actual composition and lifetime closure

The real component sequence is:

1. `root_message_begin`, initial catalogue request, actual direct code scan,
   slice Keccak, linear catalogue join and finish;
2. actual target metadata/warmth resolution, value transfer and its two undo
   records, root cold-field initialization and native launch;
3. the existing [SHA/RIPEMD driver](https://github.com/morgana-gpt/zoltraak/blob/0fb0516220c8243399b0e37ca4ec20a04d3af97c/src/programs/evm/hash_precompiles.rs#L202-L220)
   or [BLAKE2F driver](https://github.com/morgana-gpt/zoltraak/blob/0fb0516220c8243399b0e37ca4ec20a04d3af97c/src/programs/evm/blake2_driver.rs#L170-L189),
   actual compression/round components and stable result RAM;
4. actual halt `16` plus the genuine root token `72` through the adapter,
   settlement success or real rollback to mark 0 and rollback join;
5. public output hashing, paired account traversal/manifest reads,
   root-state gate and literal auxiliary/context declarations;
6. actual scratch/anchor/journal declarations closing all final timestamps.

No native request, halt, root token, settled result, account-value packet or
manifest is invented at an internal boundary. Native requests match the
actual launch; results match actual native matrices and receipts. The SHA
case has two real compression calls, RIPEMD two calls including the second
padding block, and BLAKE2F twelve actual round visits.

Fresh output RAM starts at zero and is declared with the final timestamp
from the later public-output hash read. Code raw words, bitmap and properties
use their actual final stamps. Scanner declaration advice is replayed against
those endpoints; the final trace retains the genuine declaration visits.
The code manifest declaration similarly closes its actual two readers.
Cold/frame/stack/log-metadata demands and journal capacity include the
actual used/undone cells and terminate through existing anchors. The
settled result and namespace 17 count are consumed by the public binder.

## Definition 5. Measured complete-message cost

These figures count every visit in each closed message, including account
root authentication, code catalogue, output binding and declarations.
“Native-body rows” isolates the native driver and its actual pure callees.
Keccak-F visits are distinguished operations, listed separately from Boolean
rows. These are finite execution costs, not universal worst-case budgets.

| Case | Gas in → out | Visits | Boolean rows | Boolean terms | Keccak-F visits | Native-body rows |
| --- | --- | ---: | ---: | ---: | ---: | ---: |
| SHA-256 success | 10000 → 9904 | 238 | 189446 | 1394712 | 10 | 60355 |
| RIPEMD-160 success | 10000 → 9160 | 237 | 182831 | 1285865 | 10 | 53740 |
| BLAKE2F success | 12 → 0 | 246 | 168783 | 1321467 | 10 | 39432 |
| SHA-256 insufficient gas | 95 → 0 | 145 | 75219 | 463270 | 6 | 348 |
| RIPEMD-160 insufficient gas | 839 → 0 | 144 | 75160 | 463152 | 6 | 289 |
| BLAKE2F wrong length 212 | 12 → 0 | 149 | 75096 | 462224 | 6 | 225 |
| BLAKE2F insufficient round gas | 11 → 0 | 149 | 76494 | 470744 | 6 | 1623 |

The SHA/RIPEMD gas thresholds are 96 and 840. Their insufficient-gas
components do not visit source bytes or compression. BLAKE2F wrong length
needs no source read; insufficient round gas authenticates the actual header
and final-byte view before failing. Every failed message still performs the
real value-transfer rollback and authenticates the restored account roots.

Together: 1308 visits, 843029 Boolean rows, 5861434 Boolean terms and 54
Keccak-F visits. No new matrices, component IDs or source tests were added.
The global tuple bound remains 52. Success roots differ, so their paired
account proof costs differ from the shared-root failure paths.

## Definition 6. Boundary rejection evidence and reproduction

For each of seven cases, six malformed claims reject: changed before root,
changed after root, changed literal input word, changed public output digest,
changed public gas, and a false private code-manifest digest. The first five
fail the actual complete public message multiset; the last is rejected by
the actual account traversal/matrix/manifest boundary. All 42 are temporary
executable checks, not new source tests or formal proofs.

Reproduction files are outside the source tree, with the unique prefix
`/tmp/evm-self-root-native-`:

- `compose.py`, `trace.py`, `server.rs` and its binary;
- `report.json`, seven per-case `*-report.json` and actual `*-frames.json`;
- `costs.csv`, `stage-costs.csv` and `handoff.json` with exact artifact hashes.

The runner compiles `/tmp/evm-integrated-exponentiation.json` once, uses the
published maintained native/account/public/auxiliary APIs, and validates
all actual local equations and complete port messages. Run
`/tmp/eth-verifier/bin/python /tmp/evm-self-root-native-compose.py`.
The reference trie/output libraries only supply witnesses and independent
expected claims; they do not authenticate private values in place of the
actual components. No implementation gap was found and no executable source
change was needed. Full transaction/prelude authentication, compressed
public commitments, Jaune equivalence and formal refinement are not claimed
by this literal admitted-message evidence.
