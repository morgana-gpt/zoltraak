# Scratch resource declarations in the word DSL

This family supplies zero-initialized scratch histories to inline resource accesses. It uses the [word-DSL resource linker](Word-DSL-linking.md); it does not turn reads or writes into execution components. Its three source bodies are an anchor and batches of one or sixteen declared keys. Namespace is a checked argument, rather than a separate component family for every store.

## Definition 1. Scratch namespace and cell

A **scratch namespace** is one of RAM 0, stack 3, cold-frame context 4, or log metadata 21. A **cell endpoint** is the tuple [1, namespace, owner, key, timestamp, value₀, value₁, value₂, value₃]. A value has four little-endian 64-bit limbs. The endpoint tuple preserves the existing resource interface.

The namespace admission polynomial is n(n XOR 3)(n XOR 4)(n XOR 21) = 0 in F64. Since F64 is a field, its roots are exactly those four namespaces. Two result registers and three FieldMul invocations check it. It is not an unchecked host membership predicate.

Immutable code/node histories, persistent KV entries, transient KV entries and journal histories are outside this particular namespace family. Their initialization and authentication protocols remain separate.

## Definition 2. Declaration demand

A **declaration demand** is [5, namespace, run, owner, word_limit, final_clock]. It requests a sparse set of declared cells below the exclusive word_limit, with final cell timestamps at most final_clock. The frame/resource allocation protocol must supply the intended demand and ensure that each namespace/owner is initialized once. This family does not prove global freshness of owner identifiers by itself.

Only touched keys need declaration; the sorted list can contain gaps. A resource access cannot acquire an initial endpoint merely by guessing a key: the matching declaration must supply that endpoint. Bounds on individual opcode accesses and owner lifetimes remain obligations of the relevant source families.

## Definition 3. Declaration cursor

A **declaration cursor** is the smallest key the next batch may declare. Its control tuple is [107, namespace, run, owner, cursor, word_limit, final_clock]. Channel 107 is distinct from the immutable-node cursor channel 4.

The anchor consumes one declaration demand and the final cursor, and supplies cursor zero. The anchor's named `final_cursor` input is the closing cursor value. A batch's named `cursor` input is its incoming cursor value. Both use the same control-tuple definition.

## Definition 4. Declaration batch

A batch of b keys, where b is one or sixteen, receives an incoming cursor, keys k₀ through kᵦ₋₁, final timestamps tᵢ, and final values vᵢ. Its arithmetic checks are:

- k₀ ≥ incoming cursor;
- kᵢ₋₁ < kᵢ for every subsequent key;
- kᵢ < word_limit;
- tᵢ ≤ final_clock;
- outgoing cursor = kᵦ₋₁ + 1, with no overflow.

Checked 64-bit subtraction expresses the order/time guards directly; no separately materialized Boolean comparison result is needed. The batch sends each initial endpoint (kᵢ, 0, 0) and receives its final endpoint (kᵢ, tᵢ, vᵢ). It then advances the cursor. Namespace, owner, limit and final clock are preserved in the cursor messages.

The outgoing cursor strictly exceeds the incoming cursor. Thus a finite matching collection cannot contain a closed cycle of these positive-size batches. With one demand for a namespace/owner, the anchored chain has strictly increasing, nonrepeating keys. This is the protocol invariant to establish formally; the current pass implements and validates the constraints without claiming a completed Lean theorem.

The one-key body handles the tail instead of adding a separate eight-key body. Both batch sizes share the same arithmetic chiplets. The six common input words are repeated on tail visits, so the smaller component directory has an explicit metadata cost.

## Source layouts

| Source | Primary words per visit | Chiplet invocations | Sends / receives |
| --- | ---: | ---: | ---: |
| declare_scratch_anchor | 8 | 3 | 1 / 2 |
| declare_scratch_1 | 16 | 4 | 2 / 2 |
| declare_scratch_16 | 151 | 49 | 17 / 17 |

The batch has six common inputs, six inputs per declared key, three checked differences per key, and one next-cursor result. No per-bit carry vector is committed. All resource endpoints are affine views of these words.

## Connected execution evidence

The linked fragment executes PUSH0 four times, ADD three times and STOP, using the actual opcode source bodies. Gas goes from 100 to 83 and active stack height from zero to one. The declaration provider supplies all four initial zero stack cells and consumes their final histories. There are no external stack endpoints: the public boundary contains the initial control, one declaration demand, the initial code history, the final code history and the frame-halt message.

A second complete linked proof declares sixteen untouched zero cells. The validation also rejects a duplicate declared key whose individual batch relation remains valid, a changed final value whose individual batch relation remains valid, a missing declaration, and trailing proof bytes. A native integer reference checks 227 namespace, key-limit, cursor and timestamp cases.

These executions check this declaration/linking boundary. Complete frame allocation, journal initialization, KV authentication and transaction admission are not established by them.
