# Raw single-tiling endpoint checkpoint: unbuilt

This isolated branch preserves the authored exact raw-word endpoint when the active prototype changed to the canonical chiplet repeated-block map. **It has not been compiled or validated. Do not import it as a passing backend.** The earlier StockMixedProgram gate remains a separate tested intermediate with whole-opening ring switching.

The new code commits one canonical PrimaryLayout of backend raw words, including typed auxiliary words. Legacy bit-plane packing is only uncommitted preprocessing for existing instance-first local kernels. The physical packing correction is essential: legacy Boolean-prefix packing transposes across instances, so its committed scalars are not necessarily original source words. Alignment alone cannot turn that commitment into a native-word view.

Authored pieces:

* Separately fixed native/packet and Boolean terminal targets from existing local messages, without changing their challenge order.
* A raw-word native matrix key. Native field rows retain backend physical-word indices. Packet bit maps are checked on all 64 K basis vectors before interpreting them as K-affine word maps. Dynamic packet gamma remains full E.
* A shared visit-first contraction helper accepting projected source columns. Native columns are projected raw words; the Boolean source is its prefix bits and is zero on the native-only suffix.
* Word and bit T1 coefficient pieces derived from the same raw PrimaryLayout. Field-only activity is determined by actual Boolean obligations, rather than the legacy Boolean-prefix classifier.
* Ordinary point/OOD PCS closing for field-only sources, without Phi or 64 slices. Mixed sources use a Boolean-only ring obligation beside the native point and OOD, on the same commitment.
* A distinct keyed physical layout and proof domain. Stock and current T2 entry points are intended to retain their formats.

Still required before coverage claims: compiler/type checks, the complete field-only/Boolean-only/mixed and full-E packet gate, zero/odd counts, false local/output/boundary/arity/entry controls, cross-mode rejection, and retained old-format anchors. Distinguished accelerator dispatch is not implemented here. No performance comparison or automatic planner is provided.

The active repeated-block prototype starts separately from the accepted canonical chiplet backend. This source is preserved for review and reuse; it is not its dependency.
