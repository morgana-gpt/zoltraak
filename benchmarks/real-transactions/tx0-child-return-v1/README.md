# Actual transaction-0 first child return and parent resumption

The original components now execute the first actual child and return to its
caller. The witness follows trace steps 0–387, including the root prefix,
CALL, child DIV, hashing, two storage writes, LOG3, RETURN and the following
parent instructions. It stops before the second CALL at step 388, host PC 3,338.
All executed control, gas, live stack and context joins match the retained trace.

LOG3 at step 298 consumes the actual root log-metadata demand and journal head.
Its six metadata cells are initialized by real declarations. The opcode allocates
snapshot owner 277, and the shared copy service moves 32 bytes from child frame
276's RAM offset 96 into that snapshot. Exact request, continuation and completion
packets cancel; the real copy resume emits the canonical nine-word hot control.
The global log count becomes 1, journal top becomes 5 and allocator becomes 278.
The snapshot retains the log payload when the child later overwrites its source
word with the return value. It is not a borrowed mutable log-data view.

RETURN at step 338 emits the actual halt at clock 2,244 with 115,664 gas and a
32-byte output view. The success join consumes the exact lease previously
emitted for child 276. It reads current saved-parent, stack, descriptor, size and
refund histories; the missing parent refund field is declared under its real
cold-context demand. The output bytes match the captured return blob.

The caller requested zero copied bytes. The real zero-length copy service still
runs and completes at clock 2,245. The saved parent resumes with 117,640 gas,
stack height 3 and paid memory of 3 words. Its return-data descriptor still
names the child's complete 32-byte view. The child lease cancels against its
entry and is removed from the active map; no new lease is emitted. Execution
then continues for 49 ordinary parent instructions to the next CALL frontier.

The retained fragment has 387 non-CALL opcode bodies plus one CALL, 401 body
recipe steps, and 15,948 total component visits across 165 active definitions.
There are 72 distinct residual packet rows. Complete message/final-state closure
and transaction-validity flags remain false; these counts do not measure block
occupancy or proving time. No new opcode/arithmetic circuit was added.

One attached compile/generation gate passed with four workers and a 24 GiB cap;
session 57583 exited 0 and was reaped. The preceding LOG gate also passed and is
recorded in the [summary](summary.json). No proof, backend rebuild or timing
benchmark ran. [Manifest](manifest.json) pins source/input/library/artifact hashes.
Integration source is `7a56eb2c4ef30de608468df93b120a143e55cae2`, with unchanged
core `40975fb1eab0be883f924073c25b926482462bd1`.

Next is applying the same resolver/entry ABIs to the remaining actual CALL,
DELEGATECALL and STATICCALL sites, preserving their context and output-copy
rules. Full frames, recipes and audits remain outside Git at the recorded paths.
