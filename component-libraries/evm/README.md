# EVM context manager

A component holds one `Context`. It can use the following traits without
constructing channel tuples or picking a numeric channel tag.

| Handle | Operations | Unit or key |
| --- | --- | --- |
| `Stack` | push, pop, peek, replace | 256-bit words, distance 0 is the top |
| `Ram` | grow_memory, load, store, update_word | 21-bit index of a 32-byte word |
| `Rom` | fetch in the current image, lookup in another | 32-bit image ID and word index |
| `Kv` | get, set and return the previous value | table, 160-bit account, 256-bit index |
| `Frames` | enter, frame_info, leave, settle, load_parent_word, load_child_word | zero-based depth, up to 1,024 frames |

## Building a program

1. Register `evm::RESOURCES` alongside the program components. Use `Evm`
   as the DSL configuration and `Coordinator` as WG1 state, or supply
   compatible call tags, `EvmState` and 64-bit spawn support.
2. Use a single `Catalog` per block. Publish immutable code in order, with
   consecutive image IDs starting at 1 and word indices starting at 0.
   Both the circuit and WG1 enforce this convention. Once the next image
   starts, the previous image is complete.
   Open persistent keys once in (table, account, index) order, storage first
   and account fields second. Bind code and initial values to block inputs.
3. Call `Context::begin` with a unique increasing nonzero transaction ordinal,
   an image ID, gas and `FrameInfo`. The caller constrains the ordinals.
   Use `hot()` to read registers. Call `charge` for ordinary costs and
   `set_instruction` to set the continuation before entering a child.
4. Transfer control with `ctx.dispatch(id!(next))` for a fixed destination
   or `ctx.dispatch_opcode()` for the current instruction byte. Declare the
   receiver with `#[component(wtns_inputs = evm::HOT_WIDTHS)]`, recover the
   cursor with `Context::receive(b)` and finish with `b.wtns_return([])`.
   Keep one live cursor per execution.
5. Use `leave` to resume the parent. Use `settle` at the root to close
   local histories and obtain the remaining gas. After the last transaction,
   use `Boundary` to close every published word and opened persistent key.
   Bind the resulting values to the block output.

The surrounding program supplies the instruction and exit rules, code identity,
byte slices for calldata and return data, and authenticated state boundaries.
A RAM view grants read access to the paid words of the suspended parent or
the last returned child. A fault clears the child view. A revert preserves it.

## Shared handlers

The DSL invokes `CallConvention::accept` once before building each component
with witness arguments. A single dispatch ID becomes a constant. For a body
registered under several IDs, the EVM convention extracts the opcode from
the four hot words and constrains it to the registered set. The body can read
the accepted ID with `b.component_id()`. Its receipt binds that ID and the
full context. The passive resource workers keep their own history checks.

The example registers one continuation for 8–11, 63 and 250–255. These
synthetic IDs exercise gaps in the set. Dispatching 63 reaches that one
body and produces a receipt for 63. The symbolic `id!(resume)` selects
the primary ID 8. Use `witness::component_index(id)` when indexing dense
WG1 records and WG2 layouts. A complete opcode registry should assign all
256 byte values, including unsupported ones, before using automatic IDs
for internal components.

## Execution and packing

WG1 applies each state change synchronously. It can schedule passive rows for
undo, journal release and history closure in any order. They carry immutable
inputs and never mutate the coordinator. WG2 can replay those records in
parallel. Timestamps and ordered cursors constrain the logical order.

The hot transfer is 251 bits in four WG1 words. Fields below run low to high.

| Word | Fields and bit widths |
| --- | --- |
| 0 | local tick 40, transaction 24 |
| 1 | PC 32, code image 32 |
| 2 | gas 32, stack height 11, paid memory words 21 |
| 3 | frame start tick 40, depth 10, opcode 8, read-only 1 |

A transaction starts at tick zero. Each resource operation including each undo
uses a fresh timestamp. Checked increments prevent a carry into the transaction
prefix. Multiple accesses can belong to one instruction. Gas is below 2³².
Memory growth charges the difference in C(w) = 3w + floor(w² / 512), computed
in 34 bits. At maximum gas, memory alone can pay for 1,482,142 words.

The coordinator stores stack and RAM in separate dense arrays per depth.
Push consumes the previous cell even at a reused depth. RAM reads and partial
writes treat a cell last seen before frame entry as zero. Growth itself does
no per-word work. Accessing a high index grows the backing array, and settlement
scans the allocated range, emitting one row per touched cell.

Storage, account fields and transaction-local transient storage share a sparse
map and a single undo log. Use `Table::Storage.at(account, index)` or the
corresponding `Account` or `Transient` handle. Child success leaves writes
available for an ancestor to undo. Revert and fault restore old values in
reverse order at new timestamps. Fault also burns the remaining frame gas.
Code bytes stay immutable. Reverting deployment rolls back the account's
binding to an image. Settlement discards transient keys.

## Running the two-transaction example

From the repository root on the native RS64 build used for proving, run

```sh
cargo xtask codegen evm
cargo test --locked --manifest-path component-libraries/evm/Cargo.toml
cargo test --locked --release --manifest-path examples/evm/Cargo.toml --features proof
```

The example consumes two deferred replies in reverse order, uses a Keccak
permutation result on the stack, and exercises a successful grandchild inside
a reverted call, a sibling reusing its depth, and a fault in the next
transaction. The tests change private code keys after WG1 to check the
catalogue constraints independently of native storage checks. They also
compare serial and parallel witness images and verify both ordinary and
maximum-gas inputs. Omit `--features proof` to run the witness checks alone.
