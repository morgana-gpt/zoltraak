# How wide is a channel message?

**613.74 bits per send** on the [15 mainnet blocks](rcs-workload.md).
The median is 424 bits and the 90th percentile is 1,152 bits on every
block. These totals use the baseline EVM program with 1,038 components.
The [per-block data](rcs-tuples.csv) cover 445,399,117 execution gas.
The [histogram](rcs-tuple-widths.csv) includes all 129 observed widths.

There were 202,924,218 sends and 124,541,791,443 declared bits, including
tags. Divide the combined bit count by the combined send count so that each
message has the same weight. Block means range from 539.84 bits on
25,229,951 to 798.73 on 24,697,073. The 99th percentile across the sample
is 3,536 bits.

| Width in bits | Sends | Share of sends | Share of declared bits |
| ---: | ---: | ---: | ---: |
| 424 | 60,702,163 | 29.91% | 20.67% |
| 323 | 43,357,880 | 21.37% | 11.24% |
| 360 | 42,895,524 | 21.14% | 12.40% |
| 1,152 | 20,430,618 | 10.07% | 18.90% |
| 902 | 8,887,360 | 4.38% | 6.44% |

In this sample, all 424-bit sends carry executable code records, all
323-bit sends are calls, and all 360-bit sends are scratch records.
These three widths cover 72.42% of sends. The fixed Mul256 and Keccak
ports account for 21,978,855 messages and 28,688,604,672 bits. Excluding
those two ports gives 529.74 bits per remaining send.

## Which width to use

| Measurement | Total over sends | Mean per send |
| --- | ---: | ---: |
| Declared bits | 124,541,791,443 | 613.74 bits |
| Round each message to whole 64-bit words | 2,049,101,308 | 10.10 words |
| Live prefix, removing statically zero trailing bits | 122,605,836,296 | 604.20 bits |
| Positions depending on at least one witness source | 111,420,175,028 | 549.07 bits |

The live prefix includes internal holes and constants up to the last
potentially nonzero bit. Variable positions count outputs once, even when
they combine many inputs. [Witness coverage](rcs-channels.md) instead
counts the distinct source positions of those combinations. None of the
widths depend on how many bits happened to be set during a particular run.

The receive side has 202,924,233 entries averaging 613.67 declared bits.
Each block supplies one extra public input, a 576-bit tuple containing a
tag and two hashes. The proof checks zero-extended values, so a shorter
declaration on one side can match a longer one with a zero suffix. The
combined live I/O count divided by the combined number of slots is
607.26 bits. Use the first row above for the size of a sent message.

## Reproduction

Export program stats from a timing build and use proofs verified against
that same program. Run the following command once for each direction.

```sh
for side in send receive
do
    python3 scripts/profile_components.py stats.json proofs/*.json \
        --aggregate --tuple-widths "$side" --top 10
done
```

The declared widths come from the sum of the fields in each WG2 tuple
([src/dsl/build/wg2.rs:21-31](https://github.com/morgana-gpt/zoltraak/blob/5a1ae133d518b987ab3e14f72d6a1af821c2d06d/src/dsl/build/wg2.rs#L21-L31)).
The custom receive widths include the two leading words and all port lanes
([src/verifier/vspark.rs:288-302](https://github.com/morgana-gpt/zoltraak/blob/5a1ae133d518b987ab3e14f72d6a1af821c2d06d/src/verifier/vspark.rs#L288-L302)).
The block statement supplies the public input
([examples/evm_block/src/lib.rs:141-146](https://github.com/morgana-gpt/zoltraak/blob/5a1ae133d518b987ab3e14f72d6a1af821c2d06d/examples/evm_block/src/lib.rs#L141-L146) and
[component-libraries/evm/src/block.rs:118-124](https://github.com/morgana-gpt/zoltraak/blob/5a1ae133d518b987ab3e14f72d6a1af821c2d06d/component-libraries/evm/src/block.rs#L118-L124)).

The extra live and variable columns in the CSV come from a separate scan
of the finalized affine expressions. For each tuple, find the final bit
with a nonzero constant or a witness coefficient, and count all positions
with at least one coefficient. The send and receive sums agreed with the
exported I/O and variable-bit totals for every component. The live-prefix
rule is in [src/dsl/build/vspark/lower.rs:80-94](https://github.com/morgana-gpt/zoltraak/blob/5a1ae133d518b987ab3e14f72d6a1af821c2d06d/src/dsl/build/vspark/lower.rs#L80-L94).
