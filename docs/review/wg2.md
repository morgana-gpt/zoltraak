# WG2 · compiling one store per destination word

Follow [checked_sum](../../examples/arithmetic/program/src/lib.rs#L37 "checked_sum") from two three-bit inputs to four output words. The generated names below come from `.local/arithmetic-wg2-witness/wg2_program__checked_sum/src/lib.rs`, function `write`. They identify one build. The source links point to the definitions that produced it.

## 1 · Place each logical value

The [checked addition helper](../../src/dsl/build/helpers/mod.rs#L77 "add+16") allocates two low carry bits as a witness. The high carry must be zero. During component construction, the [layout allocator](../../src/dsl/build/layout.rs#L160 "Layout::allocate+3") assigns a stable location index and creates leaf bags. [Grouping](../../src/dsl/build/layout.rs#L96 "group") sorts bags by decreasing width within a scope, preserving ties, and packs them into power-of-two groups. [Final placement](../../src/dsl/build/layout.rs#L180 "Layout::finish") writes physical offsets back to the parts.

```text
  logical value        reserved bag      Part(logical, offset, bits)
  v0   x       3 bits       4            (0, 0, 3)
  v1   y       3 bits       4            (0, 4, 3)
  v19  carries 2 bits       2            (0, 8, 2)
                            ↓
  witness Layout       10 bits → stride_words = 1
  Boolean Layout        4 bits → stride_words = 1 for each of A, B, C
```

A wide location can have several parts. A 67-bit allocation becomes 64, 2 and 1 bits, each placed separately. [Permutation lanes](../../src/dsl/build/layout.rs#L240 "Side::append_lane") keep their exact widths in declaration order.

## 2 · Invert the layout into destination words

[outputs](../../src/dsl/build/wg2.rs#L264 "outputs") traverses witnesses and image targets. Each location retrieves its parts. Each part contributes to one or more destination stores. The resulting map is indexed by image, then by destination word. Empty images disappear. Custom Keccak takes a separate branch that places two 1,600-bit values in a single witness frame.

```text
  BuiltComponent + layouts
      ↓
  BTreeMap<Option<Image>, Output>
      None             → w   → stores[0] ← v0, v1, v19
      Some(Boolean(0)) → b0  → stores[0] ← v24
      Some(Boolean(1)) → b1  → stores[0] ← v25
      Some(Boolean(2)) → b2  → stores[0] ← v26

  Store for w[0]           mask after reservation    appended piece
      v0   at offset 0            0x00f             v0[0] & 7
      v1   at offset 4            0x0ff             (v1[0] & 7) << 4
      v19  at offset 8            0x3ff             (v19[0] & 3) << 8
```

[Output::assign](../../src/dsl/build/wg2.rs#L213 "Output::assign") traverses each part twice. The first traversal reserves the padded slot and rejects overlaps or out-of-range writes. The second creates expression strings for logical bits only. [chunks](../../src/dsl/build/wiring.rs#L2 "chunks") splits at either limb boundary. Full-width masks and zero shifts disappear during generation.

[Output::check](../../src/dsl/build/wg2.rs#L251 "Output::check") requires the final reservation mask to cover all ten bits. Bits 3 and 7 are reserved but have no contributing piece. They become zero, as do the 54 high bits. [Coverage tests](../../src/dsl/build/wg2.rs#L394 "tests+4") exercise gaps, overlap and bounds.

## 3 · Schedule whole stores by producer ID

[emit_writer](../../src/dsl/build/wg2.rs#L357 "emit_writer+18") flattens the map into tuples of maximum contributing ID, destination name, word index and store. Sorting by that ID interleaves producers with their first ready writes. The emitter requires each contributing value before joining the pieces with bitwise OR.

```text
  ready   required computation                         emitted store
   19     inputs v0,v1 + zero v18 → lower_carries v19  w[0]
   24     extend v19 → v20 → incoming v21 → v0 XOR v21 b0[0]
   25     reuse v21 → v1 XOR v21                       b1[0]
   26     reuse v20,v21 → v20 XOR v21                  b2[0]

  w[0].write(v0[0] & 7u64 | ((v1[0] & 7u64) << 4) | ((v19[0] & 3u64) << 8));
```

The writer recomputes [pure carries](../../src/dsl/build/helpers/mod.rs#L44 "lower_carries") from the two input words. It consumes zero advice words. Of the three [carry_terms](../../src/dsl/build/helpers/mod.rs#L50 "carry_terms") outputs, only the incoming carries need a local value for the [Boolean row](../../src/dsl/build/helpers/mod.rs#L18 "assert_majority"). Running the generated writer with x = 3 and y = 2 gives low carries of 2, so the packed witness is 0x223. The incoming carries are 4. The three Boolean words are 7, 6 and 6.

## 4 · Turn the store plan into a callable writer

[Generated metadata](../../src/dsl/build/wg2.rs#L18 "BuiltProgram::emit_wg2_crates+6") records strides, tuple widths and record sizes. [Dispatch generation](../../src/dsl/build/wg2.rs#L339 "emit_writer") turns each retained output into a fixed-size writer argument. For component 3 the generated arm takes one word from each of four slices per row.

```text
  flat batch indices ──┐
                       ├→ write_rows → match component → loop over rows
  grouped stream ──────┘                                  ↓
                   checked_sum::write(state, inputs[2], advice[0], w[1], b0[1], b1[1], b2[1])
```

[take_words](../../witness-runtime/src/allocation.rs#L143 "take_words") removes a disjoint prefix. [write_rows](../../src/dsl/build/wg2.rs#L180 "ENTRY+76") checks that no destination remains. Only after [flat workers return](../../src/dsl/build/wg2.rs#L138 "ENTRY+34") or [all grouped jobs complete](../../witness-runtime/src/allocation/grouped.rs#L392 "write_inner+48") does [finish](../../src/dsl/build/wg2.rs#L167 "ENTRY+63") convert the buffers to initialized words.
