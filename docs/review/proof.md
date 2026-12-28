# Proving and verifying one execution

The [compiler](compiler.md) supplies a built program. The [witness writer](witness.md) supplies per-execution buffers. The caller supplies a `Statement` and retains the `Header` returned by packing. Verification needs both of these alongside the proof and a matching program key. It can run in a separate process without the witness or the `prover` feature.

## Prover

Time runs down. The public proving methods live on [`Verifier`](../../src/verifier/mod.rs#L64 "Verifier"). The key can serve many executions. Steps 2–8 show one execution using generated images.

```mermaid
sequenceDiagram
    participant C as Caller
    participant K as Key and packer
    participant P as Prover
    participant R as Reductions
    participant T as Transcript and PCS
    C->>K: 1. Build reusable key from program
    C->>K: 2. Pack WG2 into header and words
    C->>P: 3. Move words and borrow WG2 images
    P->>R: 4. Scatter into component parts
    P->>T: 5. Commit stack and start transcript
    P->>R: 6. Reduce parts then release them
    P->>T: 7. Open claims and consume stack
    P->>C: 8. Return proof with lane count
```

| Step | Source and lifetime |
| --- | --- |
| 1 | [`Verifier::vspark`](../../src/verifier/mod.rs#L103 "Verifier::vspark") borrows the built program. [`new`](../../src/verifier/mod.rs#L83 "Verifier::new") owns the boxed matrix and stores its identity. [`naive`](../../src/verifier/mod.rs#L99 "Verifier::naive") takes a sparse program by value. |
| 2 | [`pack_wg2`](../../src/verifier/prover/pack.rs#L75 "pack_wg2") borrows component ranges and witness words. The temporary [frame slices](../../src/verifier/prover/pack.rs#L135 "wg2_frames") refer to WG2 storage. The returned header and packed vector are owned. |
| 3 | [`prove_wg2`](../../src/verifier/prover/mod.rs#L102 "Verifier::prove_wg2") takes the vector by value. [`Wg2`](../../src/verifier/prover/generated.rs#L8 "Wg2") borrows ranges, images and tuple widths. The caller keeps those buffers alive through the call. [`prove` and `prove_owned`](../../src/verifier/prover/mod.rs#L91 "Verifier::prove") omit the images and borrow or move words respectively. |
| 4 | [`prove_words`](../../src/verifier/prover/mod.rs#L156 "Verifier::prove_words+12") creates a per-call [`Shape`](../../src/verifier/shape.rs#L307 "Shape::new") borrowing the key, statement and header. [`scatter`](../../src/verifier/prover/tables.rs#L319 "scatter") creates temporary parts and borrows one of two key-owned map caches, selected by the presence of WG2 images. |
| 5 | [Stack preparation and commitment](../../src/verifier/prover/mod.rs#L169 "Verifier::prove_words+25") copy borrowed words or take ownership of the supplied vector, then pad to whole lanes. The stack and commitment data remain live through opening. The transcript starts with the key identity and header/statement digest. |
| 6 | For live Mul256 calls, the prover first [reduces the integer products](../../src/verifier/prover/bitz_open.rs#L72 "prove"). The [reduction sequence](../../src/verifier/prover/mod.rs#L194 "Verifier::prove_words+50") passes the optional [Keccak prefix](../../src/verifier/prover/prefix.rs#L80 "prove") into the [quadratic layer](../../src/verifier/prover/layer.rs#L552 "prove"). After [universal contraction](../../src/verifier/prover/open.rs#L6 "universal"), the prover explicitly drops the parts. |
| 7 | [Tiling and opening](../../src/verifier/prover/mod.rs#L201 "Verifier::prove_words+57") first borrow the live prefix of the stack for [tiling claims](../../src/verifier/prover/tiles.rs#L214 "claims"), then move the stack and commitment data into the batched opening. |
| 8 | [Proof finalization](../../src/verifier/prover/mod.rs#L224 "Verifier::prove_words+80") consumes the transcript and appends a one-byte level-zero lane count. The resulting [`Proof`](../../src/lib.rs#L21 "Proof") owns its bytes. |

## Verifier

The caller retains the proof throughout. The diagram follows a successful [`verify`](../../src/verifier/mod.rs#L132 "Verifier::verify") call. A failed check returns an error to the caller.

```mermaid
sequenceDiagram
    participant C as Caller
    participant V as Verifier
    participant T as Transcript reader
    participant R as Reductions
    participant M as Program matrix
    C->>V: 9. Borrow statement, header and proof
    V->>T: 10. Split lane count and read root
    V->>R: 11. Replay prefix and quadratic layer
    V->>R: 12. Construct pending tensor claim
    V->>T: 13. Check opening and finish reading
    V->>M: 14. Evaluate claim against key
    V->>C: 15. Return final decision
```

| Step | Source and lifetime |
| --- | --- |
| 9 | [`verify` and `verify_core`](../../src/verifier/mod.rs#L132 "Verifier::verify") borrow all three inputs. [`reduce_child`](../../src/verifier/mod.rs#L187 "Verifier::reduce_child") rebuilds the shape for this call. |
| 10 | [Proof decoding](../../src/verifier/mod.rs#L204 "Verifier::reduce_child+17") separates the final byte from the transcript payload, initializes the reader with the matching identities and reads the commitment root and out-of-domain claim. |
| 11 | For live Mul256 calls, the verifier first [checks the product reduction](../../src/verifier/bitz.rs#L58 "verify"). [Replay](../../src/verifier/mod.rs#L222 "Verifier::reduce_child+35") passes the [Keccak prefix](../../src/verifier/keccak.rs#L160 "read") to [`quadratic::reduce`](../../src/verifier/quadratic.rs#L166 "reduce"). The reduction returns operands, points, a value and optional endpoints. |
| 12 | [Contraction and claim construction](../../src/verifier/mod.rs#L235 "Verifier::reduce_child+48") produce a local point for the opening and an owned [`TemplateClaim`](../../src/verifier/tensor.rs#L56 "TemplateClaim") for the program matrix. |
| 13 | [`close`](../../src/verifier/mod.rs#L291 "close") checks tiling, bit slices, ring switching and the [stacked opening](../../src/verifier/mod.rs#L373 "close+82"). [`finish`](../../src/verifier/mod.rs#L273 "Verifier::reduce_child+86") ends the reader. [`verify_core`](../../src/verifier/mod.rs#L141 "Verifier::verify_core+6") extracts only the tensor claim. |
| 14 | [`decide_fresh`](../../src/verifier/tensor.rs#L105 "Verifier::decide_fresh") borrows that claim, checks its key identity and compares the key matrix evaluation with the claimed value. |
| 15 | [`verify`](../../src/verifier/mod.rs#L133 "Verifier::verify+1") returns the decision as `Result<()>`. The temporary claim can now be dropped. The key remains reusable. |

**Separate review boundary.** A caller using `verify_core` directly takes responsibility for the pending tensor claim. [Child obligations](../../src/verifier/mod.rs#L147 "Verifier::child_obligations") and [folding](../../src/verifier/accumulation.rs#L164 "Verifier::fold_children") expose additional paths for aggregation. The final two arrows above describe the fresh-proof path only.
