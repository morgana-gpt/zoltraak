# Actual transaction-0 journal writes through the first LOG

The original component witness now follows actual trace steps 0 through 297.
Both SSTOREs, at steps 240 and 271, consume the real owned journal head, update
current storage and append actual undo triples. Control, gas, live stack and
context still match the retained execution. The first six independent raw
input vectors also match. Execution stops before LOG3 at step 298, host PC 2,510.

The first SSTORE consumes head `[21,run,1964,2]`. It changes the current value
from 9,152,196,431,453,590,450 to 2,666,196,434,627,564,466, charges 2,900 gas,
and writes its old value, key and undo header into journal index 2. The next
SSTORE uses index 3. The final owned head is `[21,run,2176,4]`; allocator 277
is unchanged. Original storage and current storage remain distinct histories.

The journal provider consumes the actual root declaration demand on channel
24 once. Existing declaration components jointly declare namespaces 8, 9 and
10 with sorted keys, common timestamps and literal initial zeros. Missing cells
are created only at the actual owned head and within its declaration bound.
Existing root undo entries at indices 0 and 1 retain their written histories.
One regenerated provider group supplies final endpoints, and retained recipe
replay reproduces exactly the same opcode/helper frames. Index 4 is already
declared for the pending LOG; its untouched initial/final cells are zero.

The ready LOG conformation has the actual journal head and allocator, and is
blocked on its six RAM namespace 21 metadata cells. Next is their genuine root
scratch demand, the emitted snapshot demand and the shared copy/resume service.
No log body or synthetic terminal is included in this checkpoint.

The fragment has 297 completed non-CALL opcode bodies plus one CALL, 306 body
recipe steps and 15,833 total component visits across 156 active definitions,
including providers. It includes three SHA3 phases at steps 185, 229 and 260.
There are 74 distinct residual packet rows. Complete message, final-state and
transaction validity flags remain false; these counts do not measure block
occupancy or proving time.

One attached compile/generation gate passed with four workers and a 24 GiB cap.
Session 20517 exited 0 and was reaped. An earlier compile-only attempt stopped
on the reporting macro's recursion limit; splitting report construction fixed
it without changing witness operations. No proof, backend rebuild or timing
benchmark ran. [Summary](summary.json) records actual storage transitions,
owned packets and the precise LOG gap; [manifest](manifest.json) pins full
source/input/library/artifact hashes. Integration source is
`b1f2ec8d9f23d3c7424c881005e52db3af034378`, with unchanged core
`40975fb1eab0be883f924073c25b926482462bd1`.
