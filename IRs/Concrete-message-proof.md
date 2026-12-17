# Typed admitted-message proofs

## Definition 1. Message claim

A **message claim** is the independently supplied
[typed admitted-message claim](Concrete-message-witness.md), containing the
literal admitted message, old/new world roots, initial/final allocator values
and expected output/log claims. The message boundary is after the transaction
prelude. Transaction admission, fees, compressed input commitments and the
unproved EVM refinement retain their existing scope.

This adapter connects a complete concrete message witness to the actual
native backend prover and verifier. It proves the supplied fixed component
program's relations and complete permutation boundary. It does not certify
an arbitrary replacement program as an EVM implementation. The verifier
supplies that program and the message claim independently of the proof.

## Definition 2. Source-domain check

A **source port** is a send or receive tuple in that fixed compiled program.
Packed execution control has nine words. A source port of at most nine words
has implicit zero at absolute word nine. Every longer source port must have
a witness-independent bit in its first word that differs from tag 2.
A fixed tag other than 2 satisfies this check. A private selection between
29 and 31 also satisfies it because bit zero is always one. A completely
unknown tag or an eleven-word selection between 2 and 30 does not satisfy it.
The check inspects the affine forms, never private frame values or an assumed
local constraint. Unsupported source programs reject before proving.

Let M be the maximum of the fixed source-port widths and the fixed public
schema widths below. M≤60 is required; M is independent of private witness
lengths and the particular claim. The current source uses M=52. This check
preserves the 64-word backend bus.

## Definition 3. Authenticated public row

For a public packet T, pad T to M words with literal zeros. Its **authenticated
public row** at address i and direction d is

`[2,i,d,T[0],…,T[5],marker,T[6],…,T[M−1]]`.

The nonzero marker is 0x45564d4d53475031 at absolute word nine. Direction is
zero for the initial message boundary and one for the final boundary.
Addresses enumerate all initial packets followed by all final packets, in the
canonical order derived from the message claim. The backend's `read_once`
payload contains everything after the leading tag and address.

No source port can equal one of these rows: a short source port has zero at
the marker position, and a longer source port has a statically different tag.
This is a tuple-level distinction, independent of witness choice. It does not
reuse EVM control packets as backend public-memory rows.

## Definition 4. Fixed boundary components

Twelve **boundary components** consume authenticated public rows. An initial
component emits the corresponding T into the EVM source program. A final
component consumes T from the EVM source program. Both directions consume
their public row; no component produces public read-once rows.

| Direction/schema | Packet words | Private frame words |
| --- | ---: | ---: |
| Initial allocator 27 | 2 | 2 |
| Authorization 89 | 19 | 19 |
| Environment 90 | 46 | 46 |
| State roots 100 | 11 | 11 |
| Auxiliary 101/0 set header | 5 | 4 |
| Auxiliary 101/1 namespace 14 account warmth | 12 | 6 |
| Auxiliary 101/1 namespace 13 slot warmth | 12 | 10 |
| Auxiliary 101/2 input word | 9 | 8 |
| Auxiliary 101/3 block/blob history | 12 | 11 |
| Final allocator 27 | 2 | 2 |
| Public summary 95 | 11 | 11 |
| Public event 96 | 28 | 28 |

Each frame contains its public row address and only the nonconstant packet
fields. Tags/subtypes, namespace 13/14 selection and the account warmth's
zero slot are constants in their respective matrices. Padding after each
schema is literal zero in the ports; no M-word private padded record is
allocated. Each component has zero Boolean rows and only affine tuple wiring.
Their internal packet tags are fixed and at least 27, so these components
cannot manufacture or consume another public read-once row through T.

A thirteenth **entry anchor** consumes the backend's ordinary empty entry
receipt. It has no semantic inputs, outputs or Boolean rows. The backend
requires one unused backing word, for which the producer supplies zero. The
anchor occurs once; it does not create an EVM authorization or any public row.
Original source component IDs, native relations and call targets are unchanged.

## Definition 5. Backend statement

The backend statement has empty ordinary public input and empty dense-RAM
boundaries. All read-once rows are reconstructed from the message claim.
The only proof-supplied count metadata is the visit count of each original
source component. The adapter derives its anchor count and all twelve
transport counts from the typed claim. Its fixed rate parameter is one.
The program/key depends on the fixed source and schemas, not private packets.

Before proving, the maintained message-witness validator checks the actual
source frames, native receipts and complete typed boundary. The adapter then
adds its deterministic boundary frames and invokes actual backend packing,
proof generation and native verification. Verification reconstructs the
statement anew from an independent claim. The serialized inspection statement
is never accepted as a source of public data.

The separation argument is: the backend supplies each authenticated public
row once; only its boundary component can consume it; that component adds
exactly the intended signed T. The empty entry receipt cancels the anchor.
Removing those pairs leaves exactly the original source permutation equation
with the message claim's initial and final packets. This argument is the
adapter contract, not a completed Lean theorem.

## Command-line interface

`tools/evm-message-proof` enables the native prover and BitZ features. Build
with its locked release manifest. Its two commands are:

```text
evm-message-proof prove SOURCE.json MESSAGE_WITNESS.json OUT_DIR
evm-message-proof verify SOURCE.json INDEPENDENT_CLAIM.json OUT_DIR
```

The prove input is the maintained typed message-witness format. Verification
requires an explicit independent claim path and source path; it does not take
private protocol endpoints or a user-supplied public packet list. The output
directory contains the proof, header, count metadata and inspection reports.
The interface generates native whole-message proofs; it does not construct a
recursive child proof.

## Baseline whole-message measurements

These are baseline-source measurements, not an optimized-final-library
speedup. They use the retained 922-component Lean/native catalogue source,
the packed-control/current backend linker and actual closed nested-message
witnesses. Both traces have zero native integer-product visits. The fixed
source plus adapter has 935 components, so its component axis remains ten bits.

| Quantity | Nested success | Nested rollback |
| --- | ---: | ---: |
| Source visits | 428 | 277 |
| Native Keccak permutations | 17 | 11 |
| Public read-once rows | 35 | 34 |
| Adapter visits / witness words | 36 / 301 | 35 / 273 |
| Live packed words | 15,810 | 10,312 |
| Tiles | 445 | 415 |
| Header word bits / logical header capacity | 14 / 16,384 | 14 / 16,384 |
| PCS stack log / logical capacity | 16 / 65,536 | 16 / 65,536 |
| Written lanes / words | 16 / 16,384 | 11 / 11,264 |
| Proof bytes | 115,521 | 105,137 |
| Source compile | 5.533 s | 5.489 s |
| Validation, key setup and packing | 5.439 s | 5.385 s |
| Native prove | 14.754 s | 14.763 s |
| Native verify | 3.371 s | 3.385 s |
| Whole command wall time | 29.72 s | 29.60 s |
| Peak resident memory | 3,180,080 KiB | 3,183,288 KiB |

Prove/verify times exclude source compilation, validation, key construction
and packing. The PCS minimum stack log is sixteen and its initial folding
factor is six: each written lane has 1,024 words. Unwritten lanes are implicit
zeros. Header word bits fourteen must not be reported as the PCS stack size.
The report reads actual written-lane counts from the verified proof envelope.

The build is ordinary Cargo release, opt level three, no debug assertions or
extra RUSTFLAGS, x86_64-unknown-linux-gnu with fxsr/sse/sse2 target features.
The host is an AMD EPYC 7443P with 48 logical CPUs. The backend pool has 24
threads; the distinct Rayon pool has 48, with RAYON_NUM_THREADS unset. The
profile is the backend's ordinary Boolean profile (x/y maxima 24, z maximum
16, chunk bits eight), protocol version fourteen and log inverse rate one.
The challenge field is F2^128; these figures are not a new end-to-end security
bound. The existing common/Keccak accounting applies; no active integer-product
security reduction is exercised by these two traces.

Independent CLI verification reconstructs the statement from a separately
supplied claim. Cached-key verification accepts both independent claims and
rejects eighteen well-formed mutations across old/new roots, output hash,
unused/admitted gas, value, allocator, literal input and warm membership.
Eight source-domain cases cover short controls, long memory records, maximum
bus width, overflow, unknown long tags, a 29/31 selection and rejection of a
legacy 2/30 selection. No source test suite or example theorem is added.

## Fixed-layout attribution

The actual backend has input bits sixteen, output bits fifteen and tuple bits
six (56 words after the adapter; the source's 52 words also rounded to six).
`sha256_compress` sets the maximum input span at 50,432 bit coordinates and
output span at 26,880 rows. `ripemd160_compress` shares both ceiling buckets at
44,352 bit coordinates and 23,904 rows. Both have zero visits in these traces.
The thirteen adapter components do not raise the input/output or component
axes. Their read-once ports set the exact tuple width to 56 while preserving
the existing six-bit tuple axis.

One justified additional success proof reused the existing tracing subscriber,
enabled only by EVM_MESSAGE_PROOF_TRACE=1. It verified and took 15.126 seconds
to prove. Its inclusive top-level phase times were:

| Phase | Wall time |
| --- | ---: |
| Universal contraction | 10.284 s |
| Common quadratic layer | 2.686 s |
| Paired Keccak rounds 11 through 1 | 1.358 s |
| Scatter and linear maps | 0.604 s |
| PCS opening | 0.107 s |
| Initial tiling | 0.050 s |
| Commitment | 0.019 s |

Nested spans overlap: the 2.234-second packed Keccak base lies inside the
common quadratic layer and must not be added again. The universal contraction
uses about 68% of this profiled proof, whereas PCS opening is small. Splitting
the large pure SHA/RIPEMD kernels is therefore a concrete fixed-layout target
for measurement. This profile alone does not establish its future speedup.
The unprofiled measurements above remain the baseline.
