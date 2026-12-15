# Concrete EVM circuits

The replacement accepts finite gate lists and explicit port tuples. Its local operations are Boolean AND, XOR, constants and selection. Keccak uses the backend's native permutation relation and compiled witness. The Rust DSL compiles these operations to Boolean matrices and fixed permutation tuples. There is no universal opcode interpreter or whole-trie verification predicate in the component table.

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
* Copy has 32 alignment components for full destination words, a shared pure byte-tail circuit and a shared completion component. The full-word components handle aliasing between source and target through checked selectors. Inactive send and receive tuples match exactly. Source domains cover RAM, calldata and raw code.
* Scratch RAM and stack declarations batch one through eight sorted keys per visit. An allocation anchor closes each declaration chain. Frame allocation and finalization must supply its demand token.
* A word-valued KV rollback visit reads the undo header, key and previous value and restores one entry. Completion checks that the trail reached the saved mark. Journal writes belong inside opcode workers. No KV read or KV write component is registered.
* RLP header parsing has seven finite prefix classes, with byte bounds, canonical length checks and a 532-byte node bound. Trie walking and writeback remain to be connected.
* Hashing has one full 136-byte rate-block component, one final component for all 136 tail lengths and the existing native Keccak-f component. Inputs use little-endian Keccak lanes. The memory loader must convert EVM byte order by static wiring.

The [measured cost table](Concrete-costs.csv) reports witness words, Boolean rows, native rows and port counts for each component. A native Keccak row count of zero means its separate native relation performs the permutation. It does not mean the permutation is free. The eight-key declaration component still spends constraints on key order, limits and closing timestamps.

## Proof boundary

[The local gate relation](../ZoltraakEVM/ZkEvm/Circuit/Relation.lean) has one witness bit per AIG node and one Boolean equation per node. Lean proves that this relation accepts exactly the result of the bitvector expression. [Primitive proofs](../ZoltraakEVM/ZkEvm/Circuit/Primitives.lean) identify arithmetic with the corresponding opcode function, source windows with shifted words, masked writes with their word formula and immediate funded gas subtraction with natural subtraction and a zero borrow bit.

The full export and import pipeline is executable. A kernel proof connecting the serialized optimized netlist and Rust matrix compiler to this local relation remains open. The XOR and multiplexer identities are proved locally. The exporter, optimizer and port encoder still need their combined refinement theorem.

## Remaining implementation

1. Add the shared fault path and the pessimistic conformation per opcode. Undefined bytes should route through the preceding opcode's pessimistic path. They get no individual component bodies.
2. Supply the remaining opcode and frame components, including numeric operations with appropriate word implementations. Inline journal operations and accesses in these workers.
3. Connect the tail circuit to the memory bus, including source padding, and supply copy initialization from each EVM command.
4. Replace trie segments by separate node opening, RLP parsing, hash streaming and path-update components. Path checkpoints belong in memory. No component should carry hundreds of node preimages or an entire DFS stack.
5. Link admission-boundary inputs, code authentication, resource demands, execution endpoints and output claims to the concrete table. Supply the refinement witness from the semantic model and prove the resulting acceptance statement.

Transaction admission, fee settlement, external cryptographic precompiles and independent Jaune equivalence retain their earlier scope. The choices above concern the executable message and its resources.
