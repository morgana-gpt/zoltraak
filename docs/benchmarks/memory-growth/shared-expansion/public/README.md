# zkEVM performance on Ethereum Osaka

[Two-page summary](zkEVM-Osaka.pdf) · [Detailed benchmark](zkEVM-Osaka-detailed.pdf) · [Throughput](throughput.csv) · [Per block](blocks.csv) · [Costs in ns/gas](costs.csv) · [Transaction initialization](transactions.csv)

## Measured throughput

The benchmark covers 15 Ethereum mainnet blocks, 4,532 transactions and 445,399,117 execution gas on one AMD EPYC 7443P. Each configuration uses one hardware thread per selected physical core. Witness workers use a subset of these cores. Each block starts with fresh buffers. All 240 measured proofs and 120 warm-ups verified.

Each of two processes warmed up on all 15 blocks and then ran two measured passes. The second process reversed the block order. For each block, its gas divided by its four-proof mean time gives its rate. Average, median, worst and best describe the 15 rates. Sustained throughput divides the full sample’s gas by the sum of the block times.

Timing starts with witness generation and includes statement setup, packing and proving. Key setup, input decoding, I/O, serialization and verification are outside this interval. Blob gas is excluded. The 256-bit products phase covers the binary reduction of integer products. The other phases and the residual sum to the same end-to-end time. Durations in the block table are mean milliseconds except for the explicitly labeled minimum and maximum.

## Costs in nanoseconds per gas

Use the scope, measurement method and gas basis together. Every cost uses 12 physical cores and 12 witness workers. A lower ns/gas value means less elapsed time per unit of gas.

- **Whole signed blocks** use total header gas and include transaction setup and supporting instructions. The current measurements cover 20 workloads. The 67 earlier measurements on the baseline version are labeled separately. Four timed proofs contribute to each block rate.
- **Opcode and precompile estimates** use gross gas charged to the named operation before refunds. They exclude faults and child execution. Blank rates indicate zero base gas or no successful observation. The account-access rows add synchronous code loading. They overlap the ordinary opcode rows. All describe the observed mainnet mix.
- **Signed initialization** covers work before launching the destination. Its main denominator is intrinsic gas. The transaction table also gives rates per base gas, per whole-block gas and per transaction. The 13 phase rows sum to the single summary row.

Estimated rates assign measured phase times to operation counts. The calibration uses three blocks totaling 39,013,696 gas. On 12 blocks outside that fit, the median absolute error of the whole-block estimate was 2.72% and the maximum was 12.10%. These checks do not bound individual opcode errors.

The baseline predates both memory refinements. The previous version skips repeated pricing for word accesses within allocated memory. The current version extends the shortcut to other memory operations and uses a shorter exact calculation for growth of one to four words. Comparison columns for opcode estimates use the same calibration for each version. Signed-block comparisons use measured times.
