# Concrete resource workers

These workers are finite circuits in the [concrete component library](Concrete.md). Each visit constrains scalar inputs, scalar outputs and a fixed number of permutation tuples. A worker may call an explicitly named hash circuit. A visit does not evaluate an arbitrary Lean predicate.

## Memory history

A memory history belongs to one namespace, one owner and one word index. Its value is a 256-bit word. A history record is the tuple (1, namespace, owner, index, timestamp, value₀, value₁, value₂, value₃), where each value limb is a 64-bit scalar. A declaration sends the initial record. A worker receives the previous record and sends the next record. A declaration receives the final record. The global permutation equation connects these visits.

Ordinary reads preserve the value and advance the timestamp. Ordinary writes replace the value and advance the timestamp. The currently registered namespaces are RAM 0, masked instruction code 1, calldata 2, stack 3, raw code 5, journal header 8, journal key 9, journal previous value 10 and node buffer 20. Word-valued KV namespaces 11–13 use the longer owner, generation and key tuple described by the [rollback worker](../ZoltraakEVM/ZkEvm/Circuit/Journal.lean).

An inactive read can send and receive exactly the same record. Its two contributions cancel from the permutation equation. The node finalization worker therefore selects only the outgoing timestamp. It does not mask all nine tuple words. The [compiler](../src/programs/evm/circuit.rs) also reuses identical port selections within one component.

## Node buffer

A node buffer is an immutable sequence of at most 532 bytes identified by a freshly allocated scalar buffer ID. It occupies at most seventeen 256-bit words in namespace 20 of the [memory history](#memory-history). Within a node-buffer word, byte order is little-endian so that groups of eight bytes directly form Keccak lanes. Conversion from EVM word byte order belongs to the calling worker.

The [node workers](../ZoltraakEVM/ZkEvm/Circuit/NodeHash.lean) use the following control tuples. Here `run` identifies the surrounding execution, `token` identifies the request, `buffer` identifies the node buffer and `digest` has four scalar limbs.

| Flag | Tuple after the flag | Meaning |
|---|---|---|
| 4 | namespace, run, buffer, cursor, limit, final timestamp | Declaration cursor |
| 5 | namespace, run, buffer, limit, final timestamp | Declaration demand |
| 10 | run, buffer, byte size, byte offset, clock, token, digest, 25 sponge lanes | Hash cursor |
| 11 | run, token, buffer, byte size, clock | Digest validation completed |
| 12 | run, token, digest | Node request |
| 13 | run, next buffer ID | Shared allocation counter |
| 15 | run | Authorization to close the allocation counter |

### Node allocation

`node_hash_start` receives a [node request](#node-buffer) and the shared allocation counter. It checks byte size between 1 and 532, advances the counter without overflow, starts the hash cursor at offset zero with zero sponge lanes and emits a declaration demand for ceil(byte size / 32) words. The allocation anchor initializes the counter at zero and consumes its final value. The entry component must supply its authorization token. That entry connection remains open.

### Node declaration

`declare_node_k`, for 1 ≤ k ≤ 8, declares k strictly increasing keys. Its [declaration cursor](#node-buffer) prevents key reuse across visits. Key and limit constraints use five bits and require 1 ≤ limit ≤ 17. Initial and final values are identical. The fixed maximal scalar timestamp bounds every closing timestamp without a per-key comparator. The buffer's declaration anchor consumes its declaration demand and closes its cursor chain.

### Node hash visit

`node_hash_full_a` reads five buffer words, absorbs seventeen lanes, calls the actual Keccak-f component, advances the offset by 136 and advances the clock by one. Alignment a is fixed per component. A 532-byte buffer permits full-block starts at alignments 0, 8 and 16 modulo 32. It requires at most three full visits.

`node_hash_final_a` handles fewer than 136 remaining bytes, including zero. Its four possible alignments are 0, 8, 16 and 24. Only buffer words containing remaining bytes advance their [memory history](#memory-history). The final-block callee masks unused bytes, inserts Ethereum Keccak padding, calls Keccak-f and returns four digest lanes. The final worker compares those lanes with the requested digest and emits the completed-validation tuple. The clock and old-timestamp checks exclude timestamp cycles in active reads.

A completed-validation tuple authenticates one buffer preimage against one requested digest. It does not yet parse a trie path, authenticate an entire account, establish a storage write or compute the updated trie root. The trie cursor and update workers must consume these validated buffers and bind every selected child or value to its parsed RLP position.

## Memory expansion

The [memory helpers](../ZoltraakEVM/ZkEvm/Circuit/Memory.lean) take gas g, old word count o, 256-bit byte offset and 256-bit byte count. Their first two outputs are remaining gas and the resulting word count. Remaining output words are constrained zero guards. The opcode worker separately charges its base price and copy price where applicable.

`memory_empty` requires byte count zero. It preserves gas and word count and does not constrain the offset. `memory_within` requires nonzero byte count and n = ceil((offset + byte count) / 32) ≤ o. It also preserves gas and word count.

`memory_grow` requires nonzero byte count and n > o. Define C(w) = 3w + floor(w² / 512). The helper computes g′ = g − (C(n) − C(o)), rejects a borrow and returns n. There is no memory potential added to g and no later allowance settlement.

Word counts use 37 bits. With initially empty memory and at most 2^64 − 1 gas, a funded execution cannot reach 2^37 words because C(2^37) exceeds that entire gas budget. Nonempty funded ranges therefore also fit the checked 42-bit byte operands. The empty-range case retains unrestricted 256-bit offsets.

For growth put d = n − o and r = o² mod 512. The circuit uses C(n) − C(o) = 3d + floor((d(n + o) + r) / 512). It computes one 75-bit product and a nine-bit remainder product. A 68-bit gas subtraction rejects a cost above the 64-bit remaining gas before its result is narrowed. The 44-bit range sum includes room for rounding and does not wrap.

The concrete memory opcode workers still need to bind these helper outputs to their outgoing execution control and to their exceptional paths. No refinement proof for these new workers is claimed before efficiency review.
