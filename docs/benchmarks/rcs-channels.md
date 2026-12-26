# How much of the witness do channels touch?

**74.22% of live witness bits** feed a send or receive tuple on the
[15 mainnet blocks](rcs-workload.md). The [per-block counts](rcs-channels.csv)
cover 445,399,117 gas. Each block contributes once. The share ranges from
72.65% on block 25,229,951 to 77.14% on block 26,235,168.

| Measurement | Bit positions | Share of all witness bits |
| --- | ---: | ---: |
| Live witness prefix | 214,880,849,468 | 100% |
| Used by send | 107,261,556,140 | 49.92% |
| Used by receive | 106,681,308,196 | 49.65% |
| Used by both | 54,449,890,160 | 25.34% |
| Used by either | 159,492,974,176 | 74.22% |

A position is a **source bit within one physical component invocation**.
Count it once on each side that uses it, then subtract the overlap for
the union. The same value in two invocations counts twice. A zero-valued
witness bit still counts if it has a nonzero coefficient. The denominator
includes gaps within the live witness prefix and excludes tail padding.
At 64-bit granularity, 2,711,339,085 of 3,391,060,548 words (79.96%)
contain at least one channel source. Round each invocation independently.

For the width of an outgoing message, see the separate
[tuple distribution](rcs-tuples.md). Across these blocks the mean was
613.74 bits, including tags. The median was 424 bits.

## Linear combinations and reuse

Each nonzero coefficient between a witness bit and a tuple output bit
counts as a reference. [Lowering combines contributions to each coefficient](https://github.com/morgana-gpt/zoltraak/blob/4fd609308bcffb3110bf5fae2b75d10cb286dd75/src/dsl/build/sparse.rs#L204-L213)
before the count. A constant contributes no source, even if it changes
the value of an output bit. [Send uses the left side and receive uses the right](https://github.com/morgana-gpt/zoltraak/blob/4fd609308bcffb3110bf5fae2b75d10cb286dd75/component-libraries/evm/src/channels.rs#L33-L41).

- There are 288,097,378,825 references, averaging **1.81 per touched bit**.
  Exactly 68,373,831,183 source bits appear once and 91,119,142,993 appear
  more than once.
- Of 222,959,954,830 output bits with a witness source, 19,004,086,147
  (8.52%) combine multiple source bits. The remaining 91.48% each depend
  on one source, possibly plus an affine constant.
- The biggest contributors to the union are instruction fetch (15.06%),
  curve point addition (14.75%), custom Mul256 (13.12%), trie branch
  (8.12%) and PUSH (5.60%). These percentages measure coverage. They
  cannot predict how much proving time a change will save.

## Overlap with ordinary constraints

Ordinary components use 186,528,359,036 live witness bits. Channels touch
133,617,662,944 (71.63%). Of the ordinary witness, 82,234,380,094 bits
(44.09%) appear in both a channel and a Boolean or field A/B/C map.
Another **51,383,282,850 bits (27.55%)** appear in a channel with no direct
gate reference. Their values still participate in the permutation checks.
This is a direct dependency count. It does not trace values across calls.

The [fixed receive ports](https://github.com/morgana-gpt/zoltraak/blob/4fd609308bcffb3110bf5fae2b75d10cb286dd75/src/verifier/shape.rs#L52-L68)
contribute a further 25,875,311,232 touched bits. Each Mul256 call contributes
all 1,024 bits. Each Keccak call contributes 1,600 input and 1,600 output
bits. The 1,600 midpoint bits are committed and stay off the port. These
custom components have their own constraints and are excluded from the
ordinary A/B/C comparison.

## Reproduction

Set EVM_BLOCK_STATS to a new filename for one proof with timings enabled.
The [optional diagnostic](https://github.com/morgana-gpt/zoltraak/blob/2be7b5608409a621a8f9eaf531f980b7c666d44a/src/verifier/stats/channels.rs#L33-L126)
walks the finalized map once per export. Load only verified proofs of the
same program. The [ranker](https://github.com/morgana-gpt/zoltraak/blob/2be7b5608409a621a8f9eaf531f980b7c666d44a/scripts/profile_components.py#L51-L82)
multiplies by each physical path's call count before grouping by name.
Use the observed column for workload totals.

```sh
for measure in channel_bits send_bits receive_bits channel_words reused_bits \
               shared_gate_bits references variable_bits mixed_bits
do
    python3 scripts/profile_components.py stats.json proofs/*.json --aggregate --by "$measure"
done
```

The same command without the aggregate flag reports each input separately.
To reproduce the ordinary-only comparison, omit components with the Keccak
or Mul256 flag set in the corresponding layout entry. Across all 1,038
physical components a separate count from the sparse entries agreed with
the exported values. This sample predates the separate alignment experiments.
