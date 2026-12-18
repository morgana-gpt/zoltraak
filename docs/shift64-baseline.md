# Local Boolean baseline for variable 64-bit shifts

The relation has three raw word ports, in the order amount, input and result. The amount is an integer from 0 through 63. The public mode selects result = input·2^amount modulo 2⁶⁴, or result = floor(input/2^amount). Full 256-bit EVM amount checks and neighboring-limb selection remain in the surrounding word program.

This baseline is a dedicated local RS64/GKR chiplet. It does not lower a variable shift into a sequence of global word instructions, commit intermediate shifted states, or reuse the mask/field-multiplication lowering under another name.

## Circuit and protocol

The local state consists of 64 current data bits, six amount bits and 64 original result bits: 134 wires. Circuit stage k selects a shift of 2ᵏ, for k from 0 through 5. At output position i, let x be the current bit, y the bit 2ᵏ positions away in the selected direction, or zero outside the word, and b the corresponding amount bit. The next bit is x + b(x+y), over GF(2). Each stage has 64 Boolean products; amount and result bits pass through linearly.

All six mux layers have shape 134 → 134. A final 134 → 64 linear layer forms the XOR of the computed state with the original result. Thus there are 384 Boolean products and a linear equality comparison. The generic GKR engine transposes purely linear layers without an extra RS message, so only the six mux layers require nonlinear layer proofs.

The nonlinear layers use the same nonzero-claim RS64/GKR protocol as the dedicated narrow multiplier: 128 samples per layer, cubic invocation/wire sumchecks and sparse wiring transposes. After reversing those layers, six interpolation-coordinate rounds normalize the packed invocations. These six rounds are distinct from the six circuit mux stages.

The final raw-word boundary sends all 64 slice claims for every original port. It checks the amount's omitted high bits are zero, verifies the leaf functional, then samples port-batching and ring-switch challenges. Only the original three word functionals cross into the public K-linear matrix and commitment. The amount's range check contributes its separate random-point linear-check error term.

## Reusable raw-word interface

The raw GKR adapter takes the public circuit, a circuit-input bit map and explicit zero masks for the original word ports. A source bit can refer to any bit of any raw port, or to the public active-invocation bit. The latter is 1 only on live calls and is opened as the known live-prefix selector, so it needs no witness word.

Zero masks are actual verifier checks on complete raw slice claims. They do not assume that a producer truncated or bounded a word. All raw claims are fixed before batching and Φ. The input map and circuit must be bound by the surrounding public program and role/count header.

The prover uses the existing 64-by-64 transpose kernel on local invocation blocks. This packing is confined to the chiplet workspace; the upstream execution, tilings and universal map remain word based. The same adapter supports a compact byte-selection circuit with six word ports and explicit index/result width checks, without an old-expression importer.

## Representation and comparison boundary

The three external image words cost 24 bytes per invocation before padding. If amount and input already exist, the result adds one committed word, or 8 bytes. There are no committed intermediate mux states.

Retaining all packed local circuit states, including its input and final linear residuals, uses 1,002 Boolean coordinates: 125.25 bytes per invocation when the count is a multiple of 64. The largest baseline field-fold payload is 100.5 bytes per invocation, and its padded cubic table is 256 bytes per padded invocation. These are derived payload counts, not measured peak RSS.

The local proof stream has 18,288 bytes for up to 64 invocations and adds 288 bytes per additional high-invocation dimension. This excludes the shared word commitment and opening. It must be compared with the complete mask + conjunction + field-multiplication program, including its auxiliary result words and transport costs, rather than with the mask protocol alone.

No timing comparison is claimed here. This is the executable Boolean baseline needed for that comparison.

## Current validation

Actual local transcripts accept 138 cases covering both modes, all 64 amounts and ragged batches. They reject 192 altered-result, mode, count, range and trailing-data cases. Independent coordinate checks verify 138,824 entries of the local raw-input packing against the original words. The local proof sizes match the formula above.

Full acceptance still requires the caller's shared-transcript word transport and commitment opening. The local functional-evaluation controls are not a replacement for that integration.
