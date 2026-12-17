# Packed Boolean first-message projections

Status: isolated candidate; the original and varied-storage proof pairs pass exact bytes. Adoption awaits a separately measured combined control. This branch starts at published main `48c7bb2fbe5d742167ed18fde2a4fbbe1333ba2a` and includes neither the topology-plan prototype nor the fixed-XOR kernel candidate.

## Level and objects

This is a prover algorithm for the common RCS gate check. An RCS component is a fixed local constraint system; a visit supplies one instance of its witness. One captured Boolean constraint row contains the original A, B and C linear-map evaluation bits across that component's L visits. Its row index identifies the component and gate row. A weight contains arbitrary field coordinates on the instance axis and separate coordinates/scales on the other axes. The existing row-tail calculation multiplies those other coordinates together.

The candidate handles only the first instance-axis message, while ABC is still Boolean and κ=1. Native/field rows, RMFE projection, bound Boolean lookup rows, and later axes keep the existing general evaluator. No program, matrix, claim, protocol parameter or message degree changes.

## Mathematical representation

For an adjacent pair define e₀=a₀b₀+c₀, e₁=a₁b₁+c₁ and d=(a₀+a₁)(b₀+b₁). These remain bits, including when the row violates its gate equation. Let α and β be this weight's even and odd instance coordinates. Six projections sum e₀, e₁ and d separately against α and β:

E₀=Σαe₀, O₀=Σβe₀, E₁=Σαe₁, O₁=Σβe₁, Dₑ=Σαd, Dₒ=Σβd.

For this row and weight, with its own row-tail t, the exact four coefficients are

t · [E₀, O₀+E₁+Dₑ, E₀+O₀+E₁+O₁+Dₒ, Dₑ+Dₒ].

Each weight is projected and scaled separately. The tail is applied once to each resulting coefficient, normally four field multiplications per row/weight. No tail is factored across different weights. No valid-row or equality-table assumption is used.

## Representation and state rules

The method reads 64 source bits at a time. It masks ABC beyond logical length L before portable SWAR extraction of even/odd 32-bit planes. Residual and difference planes use AND/XOR, and set plane bits select field weights to XOR. This avoids the first message's large field buffer and per-pair field multiplications.

Missing operand words and weight coordinates are zero. An odd last source pair is retained: its odd ABC is zero, while its actual odd weight β still participates in the off-cube coefficients. Bits and extra words past L are ignored. Captured affine constants already occur in ABC and receive the same liveness mask.

The dispatch requires BooleanRows, axis 0, no bound challenges, lookup exactly [0,1], and κ=1. The method reads original state only. First bind, weight folding, later lookup messages, three-bind materialization and terminal evaluation remain unchanged. The original field-valued Boolean message method is retained as the fallback and numerical oracle.

The approved independent mathematical review is recorded verbatim in `IRs/data/boolean-first-message-math-review.md`, SHA256 `2f5b71f21c1672411ff4859d51ddd0f957a3db3ae1dfa1ab57495b35e7a7988f`. It establishes the coefficient identity for arbitrary bits/weights, the odd-source/odd-weight distinction, and the read-only-state implication for all later messages. Reviewed baseline: [capture](https://github.com/morgana-gpt/zoltraak/blob/48c7bb2fbe5d742167ed18fde2a4fbbe1333ba2a/src/verifier/prover/layer.rs#L76-L110), [row-tail](https://github.com/morgana-gpt/zoltraak/blob/48c7bb2fbe5d742167ed18fde2a4fbbe1333ba2a/src/verifier/prover/cubic.rs#L112-L119), and [general coefficient evaluator](https://github.com/morgana-gpt/zoltraak/blob/48c7bb2fbe5d742167ed18fde2a4fbbe1333ba2a/src/verifier/prover/cubic.rs#L383-L398).

## Executable validation and frozen builds

The native tool release build passes. Five scoped real-library checks pass: all 64 Boolean pair tuples with arbitrary/short field weights; dirty/missing/constant words and 63/64/65 boundaries; the odd-source/nonzero-beta example; guard fallbacks; and every future message, bind, materialized row and terminal against a dense reference, using equality-table and arbitrary unequal-tail weights. Empty and short layouts are included. Generic default-feature, native all-target and no-prover library compilation checks pass. The executed oracles use the root workspace's native debug test profile; the runtime executable uses the separate tool-native release profile. Both lockfiles are recorded explicitly.

Implementation: [initial dispatch, six projections and retained generic fallback](https://github.com/morgana-gpt/zoltraak/blob/82e13b1d29040703e416266ee4b74d65b771ad1f/src/verifier/prover/cubic.rs#L157-L251), [portable extraction and projections](https://github.com/morgana-gpt/zoltraak/blob/82e13b1d29040703e416266ee4b74d65b771ad1f/src/verifier/prover/cubic.rs#L450-L472). No proof was run by this child. Root's original and varied-storage runs verified 70 proofs, rejected changed public coordinates and produced 35 identical paired proof byte strings. Larger packed cases improve, while small dense controls regress; the independent [original-workload runtime report](https://github.com/morgana-gpt/zoltraak/blob/06e14dcc35f10b9d468dd8698bc113c7c87c8fcb/IRs/Prover-boolean-first-message-runtime.md#L30-L79) and [unchanged-kernel code-generation control](https://github.com/morgana-gpt/zoltraak/blob/06e14dcc35f10b9d468dd8698bc113c7c87c8fcb/IRs/Prover-boolean-first-message-runtime.md#L83-L127) retain the ranges and caveats. A separate combined candidate will be measured before adoption.

The current-key e16-derived harness is unchanged: source SHA256 `6d64112b211a572e2884e8591161042d63737c078990dd5bf265cae6d5ce9ce3`, candidate executable `4009962d55ed282407b82564d08ee10ddb9fe11e9a9f6b64d020bde187a56a9c`, library `bbc907b52d73b74e0e717af4d6a022c259c1e5069d38024d1c5c531cd1b85c96`. The exact e86 generic matched-gas harness was additionally frozen against that same library, without rebuilding or executing it; its candidate executable SHA256 is `2c15e694306e8685c26a489115abc91b0ba3971a05197469226b6a8ebeb765e1`.

Raw records: `IRs/data/boolean-first-message-{build,validation,matched-gas-build}.json`. Native runtime tool lock SHA256 is `87aa6882442d4f6b84df1972aa49892587ff94b3d37b098463dc99775b0d5ef3`; root test/check lock SHA256 is `c2c59ca0b3b3fe23e31f3325705e8aa35ac25b35c6973c108d1531f5ad76580b`.
