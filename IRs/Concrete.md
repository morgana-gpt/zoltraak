# Concrete EVM circuits

The replacement accepts finite gate lists and explicit port tuples. Its local operations are Boolean AND, XOR, constants and selection. Keccak uses the backend's native permutation relation and compiled witness. SHA-256 compression has an explicit Rust DSL circuit. The Rust DSL compiles these operations to Boolean matrices and fixed permutation tuples. There is no universal opcode interpreter or whole-trie verification predicate in the component table.

This is a partial implementation. The [former fixed-port model](Fixed.md) remains useful as a specification. Its earlier completion claim did not establish a runnable EVM.

## Construction and execution

The [Lean exporter](../ZoltraakEVM/ZkEvm/Circuit/Export.lean) starts with finite bitvector expressions and uses the standard library's verified bitblaster. It emits a list of backward references. XOR and multiplexer patterns are recovered from the AIG so that the backend can use affine wiring. The [Rust compiler](../src/programs/evm/circuit.rs) validates references, discards unreachable gates, constructs constraints and generates witness kernels.

The [component tool](../tools/evm-components/src/main.rs) compiles the exported library, reports actual matrix sizes, exports a backend program or executes a component's witness kernel. Execution also evaluates its local matrix equations. It does not construct an EVM execution proof.

From the repository root, run the following commands.

```sh
cd ZoltraakEVM
lake build export-evm-circuits
.lake/build/bin/export-evm-circuits .lake/evm-circuits.json
cd ..
cargo run --locked --manifest-path tools/evm-components/Cargo.toml -- \
  ZoltraakEVM/.lake/evm-circuits.json describe
```

Replace `describe` with `export /tmp/evm-program.json` to obtain the actual backend component table. `run NAME WORD...` takes decimal 64-bit input limbs, low limb first. Components with resource ports require a surrounding program to establish the permutation balance.

## What is implemented

* Funded ADD, SUB, AND, OR and XOR have explicit control and stack/code ports. They check stack bounds, subtract gas immediately, check timestamps and bind the fetched byte to the low byte of the guessed next dispatch label.
* SHL, SHR and SAR have separate components for amounts below 256 and amounts at least 256. The low case checks the upper input bits and uses an eight-stage shifter. There is no 256-stage shifter.
* LT, GT, SLT, SGT, EQ, ISZERO, NOT and CLZ have funded opcode workers. BYTE and SIGNEXTEND split at index 32. Their low components use five index bits, and their high components return zero or the unchanged value. Unary workers use one stack interaction and one instruction interaction.
* Copy has 32 alignment components for full destination words, a shared pure byte-tail circuit and a shared completion component. The full-word components handle aliasing between source and target through checked selectors. Inactive send and receive tuples match exactly. Source domains cover RAM, calldata and raw code.
* Scratch RAM and stack declarations batch one through eight sorted keys per visit. An allocation anchor closes each declaration chain. Frame allocation and finalization must supply its demand token.
* A word-valued KV rollback visit reads the undo header, key and previous value and restores one entry. Completion checks that the trail reached the saved mark. Journal writes belong inside opcode workers. No KV read or KV write component is registered.
* Memory expansion has three pure helpers for an empty range, a nonempty range within existing memory and funded growth. Growth computes the exact expansion cost and immediately subtracts it from remaining gas. The [resource description](Concrete-resources.md#memory-expansion) specifies the widths and arithmetic. There is no deferred allowance or gas settlement step.
* RLP header parsing has seven finite prefix classes, with byte bounds, canonical length checks and a 532-byte node bound. Trie walking and writeback remain to be connected.
* The [node hash service](Concrete-resources.md#node-buffer) allocates an immutable buffer, streams full blocks and validates its final digest through actual calls to Keccak. Node declarations handle up to eight keys per visit with five-bit indices. No worker carries a trie catalogue or a DFS stack.
* Keccak has one full 136-byte rate-block component, one final component for all 136 tail lengths and the existing native Keccak-f component. Finalization returns only the four digest lanes. The full-block wrapper uses separate request and reply tuples. Its ordinary call ABI would unnecessarily double the rounded global bus width. Inputs use little-endian Keccak lanes. The memory loader must convert EVM byte order by static wiring.
* SHA-256 compression includes the 64-round schedule and feed-forward in one bounded circuit. Its additions materialize 32-bit results and use sparse carry equations. It takes twelve packed scalar words and returns four. Padding, gas, resource ports and the precompile driver remain to be supplied.

The [measured cost table](Concrete-costs.csv) reports witness words, Boolean rows, Boolean matrix terms including constants, native rows, port counts and the longest tuple for each component. Matrix terms matter as well as row count. Inlining affine addition results throughout SHA-256 made those forms dense. Materializing the results retains sparse equations. A native Keccak row count of zero means its separate native relation performs the permutation. It does not mean the permutation is free. The eight-key scratch declaration component still spends constraints on key order, limits and closing timestamps. The specialized node declaration uses the fixed node bound and the maximal closing timestamp to avoid that general bookkeeping.

The current catalogue has 161 component IDs. This includes standalone helpers as well as workers that inline the same functions. It is a library for implementation review, rather than a prediction of the deployed table after entry-point linking and removal of unused helpers.

| Component class | IDs | Current coverage |
|---|---:|---|
| Standalone word and copy helpers | 53 | Arithmetic, comparisons, shifts, word windows and byte tail |
| Funded opcode workers | 23 | Eighteen opcode bytes, with extra shift and index cases |
| Copy workers | 33 | Thirty-two alignments and one completion |
| Scratch declarations | 18 | RAM and stack anchors and batches |
| Rollback workers | 2 | Word restoration and completion |
| RLP headers | 7 | Canonical prefix classes |
| Node allocation, declaration and hashing | 18 | Two allocation workers, nine declaration workers, seven hash workers |
| Immediate memory charge helpers | 3 | Empty, existing range and growth |
| SHA-256 compression | 1 | Compression kernel |
| Keccak wrappers and permutation | 3 | Full block, final block and native permutation |

The longest tuple is 52 words, so the rounded word axis is 64. Eight node declarations use 923 Boolean rows. A full node hash visit uses 2,325 rows plus its Keccak call, and a final visit uses 4,032 rows plus its final-block callee. SHA-256 compression uses 26,880 rows and 279,191 Boolean terms. These are compiled circuit costs, without workload frequency estimates.

## Proof boundary

[The local gate relation](../ZoltraakEVM/ZkEvm/Circuit/Relation.lean) has one witness bit per AIG node and one Boolean equation per node. Lean proves that this relation accepts exactly the result of the bitvector expression. [Primitive proofs](../ZoltraakEVM/ZkEvm/Circuit/Primitives.lean) identify arithmetic with the corresponding opcode function, source windows with shifted words, masked writes with their word formula and immediate funded gas subtraction with natural subtraction and a zero borrow bit.

The full export and import pipeline is executable. A kernel proof connecting the serialized optimized netlist and Rust matrix compiler to this local relation remains open. The XOR and multiplexer identities are proved locally. The exporter, optimizer and port encoder still need their combined refinement theorem.

Further proof integration, including baseline Boolean circuit proofs, is deferred until the component library and its costs have been reviewed. New workers are concrete implementations for that review. They do not establish full EVM equivalence yet.

## Remaining implementation

1. Add the shared fault path and the pessimistic conformation per opcode. Undefined bytes should route through the preceding opcode's pessimistic path. They get no individual component bodies.
2. Supply the remaining opcode and frame components, including numeric operations with appropriate word implementations. Inline journal operations and accesses in these workers.
3. Connect the tail circuit to the memory bus, including source padding, and supply copy initialization from each EVM command.
4. Add the trie cursor and path-update components around the implemented node allocation, declarations, RLP headers and hash streaming. Path checkpoints belong in memory. No component should carry hundreds of node preimages or an entire DFS stack.
5. Complete SHA-256, RIPEMD-160, BLAKE2F and identity precompile drivers and their remaining kernels. Only precompiles involving bigint multiplication are excluded from the component-library goal.
6. Link admission-boundary inputs, code authentication, resource demands, execution endpoints and output claims to the concrete table. After efficiency review, supply the refinement witness from the semantic model and prove the resulting acceptance statement.

Transaction admission, fee settlement and independent Jaune equivalence retain their earlier scope. The component-library goal concerns executable message execution and its resources. The already supplied memory-expansion helpers still need to be bound to the funded and fault paths of the concrete memory opcode workers.
