# Actual transaction-0 child through DIV, hashing and warm storage

The original component witness now follows actual trace sequences 0 through
239: the root prefix, its first CALL and the first child through two SHA3
operations and warm SLOAD. It stops before the first SSTORE at sequence 240,
host PC 2,331. Control, gas, live stack and execution context match the retained
actual trace throughout. The independent first six raw input vectors still
match exactly.

At sequence 78, the DIV conformation calls the actual compiled integer helper
ID 884 with 8 argument words and 8 returned words. Its identity, arity, resource
freedom and static transitive call graph are checked from the same Program.
Advice execution uses only that certified ID; its preliminary frames are
discarded. The actual opcode invocation records its own nested helper frames.

At sequences 185 and 229, SHA3 hashes the actual 64-byte child RAM slice.
Each prepare emits an owned request and saved continuation. The existing
slice service executes distinguished Keccak and the actual resume component
writes the digest over its reserved stack word. Every source history is checked
against the current ledger, and request, completion and saved-control packets
cancel internally. The hot successor clock comes from actual hash completion.
No new opcode, hash or arithmetic circuit was added.

The first SLOAD at sequence 186 selects the warm conformation, ID 252.
Its current value is the authenticated initial value 9,152,196,431,453,590,450,
and its warmth bit is 1 from the access list. The future Q0 value is a separate
final-state promise and does not replace the current value. The operation
charges 100 gas. All 37 SLOADs in the retained transaction are warm; the first
needed journal append is at SSTORE 240.

The retained fragment has 239 completed non-CALL opcode bodies plus one CALL,
246 body recipe steps, and 15,771 total component visits across 151 active
definitions including code and state providers. There are 89 distinct residual
packet rows. Complete journal, return, root and final-state closure remain;
`closed_message`, `trie_authenticated` and `full_transaction_validity` remain
false. These counts do not measure full-block occupancy or proving time.

One attached driver compile/generation gate passed with four workers and a
24 GiB cap. Session 37337 exited 0 and was reaped. No proof, backend rebuild or
timing benchmark ran. [Summary](summary.json) gives exact helper arguments,
hash requests/completions and the actual stop; [manifest](manifest.json) pins
source, inputs, compiler libraries and full artifact hashes. Core source remains
`40975fb1eab0be883f924073c25b926482462bd1`, with driver integration
`ae0e32fc4af0d74887b95b02f715bc412763b3d8`.

Next is the existing journal declaration protocol and actual owned head for
SSTORE. The copy and successful-return adapters are source-only at this
checkpoint. Full frames, recipes and audits remain outside Git at the manifest's
artifact directory.
