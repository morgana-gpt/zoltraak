# Actual transaction-0 witness through the first CALL entry

The original components now execute the first actual CALL of transaction 0.
The witness loads and Keccak-checks all six code images selected by the actual
account inventory. Existing account-trie and public auxiliary jobs supply the
initial account, storage, warmth, calldata and environment histories. The first
65 immediate opcode steps still match control, gas and live stack values from
the recorded execution; the first six raw input vectors match the independent
entry vectors.

The actual CALL preparation, target resolution and plain entry kernels then
consume their generated packets. The target is the warm WETH account with
zero transferred value and 68 input bytes borrowed from the parent RAM.
Resolution selects generated code handle 5, whose image has 3,124 bytes.
The entry kernel derives child gas 124,526 and saves parent gas 1,976, parent
paid memory size 3 and parent stack height 3, including its reserved result.

The child owner is 276, derived from the actual allocator rather than the
host frame number. The account provider consumes allocator 8 and returns 276;
entry consumes 276 and returns 277. Only the actual child declaration demands
authorize fresh zero RAM, stack and cold fields. Source child depth is 1;
its host trace frame is 1. The child starts at its actual first PUSH1 with
empty stack and zero paid memory. Execution stops there, without a synthetic
halt. The next work is child execution, then return and parent resumption.

The gatherer now cancels exact send/receive pairs of resource tuples. An
otherwise unknown input may receive a canonical zero only when dependency
analysis proves it irrelevant to every remaining port, call, return and zero
constraint. Every whole-word Select condition remains checked, including
conditions nested inside canceled tuples. This creates no missing RAM history.

The gate has 15,571 component visits across 138 active definitions, including
code and state providers, with 91 distinct residual packet rows. Final Q-root
history endpoints remain promises to be discharged by execution and complete
resource closure. Provider reports in the recorded JSON are validated initial
previews; the retained recipe refreshes final timestamps after this prefix.
`closed_message`, `trie_authenticated` and `full_transaction_validity` are all
false. These counts are for an open fragment, not a full-block occupancy sample.

One attached driver compile/generation gate passed with four workers and a
24 GiB cap; session 48509 exited 0 and was reaped. No proof, backend rebuild or
timing benchmark ran. [Summary](summary.json) and [manifest](manifest.json)
pin source, input hashes and artifact hashes. The executable used integration
source `b9eb75243a41739029c97f3bea80ab2b3a3d4251` and unchanged core
`40975fb1eab0be883f924073c25b926482462bd1`. A later assertion-only correction
swaps the saved height/memory comparison; both recorded values are 3. It also
clarifies preview labels and does not change the recorded kernel inputs.

Earlier gates in the summary record CALL preparation and the catalogue
refactor. With no additional images, the refactored catalogue produces exactly
the previous frames and recipe bytes. With the actual inventory, all six image
hash/scanner/catalogue jobs pass. Full frames, recipes and audits remain outside
Git at the recorded artifact directories.
