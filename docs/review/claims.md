# Prover · where each claim goes

The common layer produces one weighted evaluation of eight image channels. Universal contraction splits it into two obligations. The key answers one. The committed witness answers the other. Follow **m** and **p** below to see exactly where they separate.

```text
 native gates τ           RS64 gates q             permutation roots L,R
       │                    │ μ weights                 │ tree → parent
       └────────────────────┼───────────────────────────┘
                            ▼
  1   shared rounds   y[instance] → z₀[component] → ρ[row prefix]
       │                    │ normalize 6 bits          │ add child bit
       ▼                    ▼                           ▼
      A,B,C              BitA,BitB,BitC               Left,Right
       └────────────────────┼───────────────────────────┘
  2                         ▼
      V = weighted sum of image evaluations at y,z₀ and three row views
                            │     transpose rows through the key matrix
  3                         ▼
      product sumcheck      d[selector] → x[column] → z[component]
                            │
               ┌────────────┴───────────────┐
  4            ▼                            ▼
      m = matrix functional        p = W(x,y,z)  ← unaugmented witness
      operands, (d,x), z₀, z                │
               │                            ├── optional Keccak endpoints
  5            │                            ▼
               │                   tile weights → source bit sumcheck
               │                   6 bit coordinates + H word coordinates
               │                            │ 64 slices
               │                            ▼
               │                   ring switch + OOD → WHIR → finish
               ▼                            │
  6   decide_fresh(m) ◀─────────────────────┘ verify_core returns claim
```

| Stage | Prover construction | Verifier interpretation |
|---|---|---|
| 1 · Bind | [Initial queries and schedule](../../src/verifier/prover/layer.rs#L361 "prove+12") | [Gate and product claims](../../src/verifier/quadratic.rs#L172 "reduce+6") share only their active rounds. |
| 2 · Combine | [Normalize Boolean rows](../../src/verifier/prover/layer.rs#L410 "prove+61") and [assemble operands](../../src/verifier/prover/layer.rs#L452 "prove+103") | [Construct V](../../src/verifier/quadratic.rs#L235 "reduce+69") from the native triple, scaled Boolean merge and both sides corrected for active slots. The verifier reconstructs V. The prover passes operands, y and z₀ forward. |
| 3 · Contract | [Weight rows and transpose](../../src/verifier/prover/open.rs#L26 "universal+20") then [fold columns](../../src/verifier/prover/open/columns.rs#L136 "prove") and [components](../../src/verifier/prover/open.rs#L62 "universal+56") | [Split the point and check the product](../../src/verifier/mod.rs#L207 "Verifier::reduce_child+44"). |
| 4 · Split | [Write m then p](../../src/verifier/prover/open.rs#L63 "universal+57") | [Build LocalPoint and TemplateClaim](../../src/verifier/mod.rs#L217 "Verifier::reduce_child+54"). The logical witness drops d. The matrix retains both component points. |
| 5 · Open | [Mix endpoints](../../src/verifier/prover/tiles.rs#L144 "claims+7") and [open with the out-of-domain sample](../../src/verifier/prover/mod.rs#L112 "Verifier::prove_words+41") | [Combine targets](../../src/verifier/mod.rs#L284 "close+25"), [check slices and ring switch](../../src/verifier/mod.rs#L296 "close+37"). |
| 6 · Decide | [Finish proof bytes](../../src/verifier/prover/mod.rs#L124 "Verifier::prove_words+53") | [verify_core returns the remaining claim](../../src/verifier/mod.rs#L108 "Verifier::verify"). [decide_fresh](../../src/verifier/tensor.rs#L105 "Verifier::decide_fresh") checks m against the key. |

## Coordinate assignment

Read each vector left to right from coordinate zero. A bit identifies a Boolean table axis. After a round its assigned value is a field challenge. Slices use an exclusive upper bound. **A** is output row width, **X** input column width, **Y** instance width, **Z** component width, **S** slot width, **D** tuple word index width and **H** header.word_bits. See [Shape](../../src/verifier/shape.rs#L334 "Shape::y") and [Program](../../src/verifier/shape.rs#L100 "Program::z").

```text
  sampled τ, q       [ row A          ][ instance Y ][ component Z ]
  shared rounds      [ instance Y ][ component Z ][ ρ max(A,S−1)  ]
                       └─ y           └─ z₀          └─ reused prefixes

  native row         [ ρ[0:A]                                      ]
  Boolean row        [ b[0:6]        ][ ρ[0:A−6]                   ]
  tuple slot         [ child ][ ρ[0:max(S−1,0)]                    ]
  tuple row axis     [ word index D ][ physical slot S ][ zero pad ]
                       γ[word]         slot equality

  contraction        [ d ][ x[0:X] ][ z[0:Z] ]       1 + X + Z rounds
                      └──── u ─────┘
  key tensor axis    [ op 3 ][ row A ][ d ][ x X ][ component Z ]
  witness point      [ x X ][ y Y ][ z Z ]            no d, no z₀
```

At [each common round](../../src/verifier/prover/layer.rs#L298 "Common::round") all active streams write their messages before the prover samples one challenge and binds it in each stream. The [tuple fingerprint](../../src/verifier/prover/layer.rs#L176 "bus") uses one γ weight per tuple word and a separate β shift.

The [schedule](../../src/verifier/quadratic.rs#L65 "Schedule::new") stops each row stream independently. [Boolean normalization](../../src/verifier/quadratic.rs#L209 "reduce+43") supplies six fresh low coordinates. The shared prefix starts at ρ[0] again. The [child challenge](../../src/verifier/quadratic.rs#L233 "reduce+67") goes at slot position zero. With S = 0 the slot still has a virtual child coordinate. [Operands::at](../../src/verifier/tensor.rs#L24 "Operands::at") evaluates the extra coordinate at index zero. γ is a vector of word weights, not a sampled D-coordinate point.

**Worked assignment.** With A = 9, S = 3 and D = 2, the native row uses ρ0…ρ8. The Boolean row uses b0…b5 followed by ρ0,ρ1,ρ2. A tuple row uses two word bits weighted by γ, then child,ρ0,ρ1 and four zero-padding bits. These are illustrative widths.

## What the selector changes

```text
  logical index         0        1          2     3     4     5    …
  (column, d)         (0,0)    (0,1)      (1,0) (1,1) (2,0) (2,1)
  matrix side           M₀     constant     M₁    0     M₂    0
  witness side          W₀     support      W₁    0     W₂    0

  final product = m · ((1+d) · p + d · eq(x,0) · support(y,z))
```

The [column implementation](../../src/verifier/prover/open/columns.rs#L15 "Term") keeps the even entries dense and handles the single odd contribution separately. [The final equality](../../src/verifier/mod.rs#L212 "Verifier::reduce_child+49") explains why p is the plain witness evaluation. The [tensor weight](../../src/verifier/tensor.rs#L86 "TemplateClaim::weight") combines z₀ and z with a third component argument through a triple equality sum. A fresh claim describes a weighted functional over the tensor, rather than a single evaluation at the concatenation of its fields.

## From logical coordinates to a packed word

For each tile let **a** be its free local bits and **b** its free instance bits. The high coordinates select a fixed local range and instance range. All component coordinates select the tile's component. The remaining low coordinates are reordered as follows.

```text
  whole word      [ x[0:6] ][ y[0:b] ][ x[6:a] ]
  other tile      [ y[0:b] ][ x[0:a]           ]
                         ↓  weighted pieces at source offsets
  new point       [ low 6  ][ word index H      ]
                         ↓
  64 slices at the word point → evaluate at low 6 → v
```

[Piece construction](../../src/verifier/prover/tiles.rs#L17 "pieces") and the [whole-word predicate](../../src/verifier/tiling.rs#L82 "Program::whole_word") determine the permutation. The source point is sampled afresh. The [eight-coordinate fast path](../../src/verifier/prover/tiles.rs#L155 "claims+18") puts its two extra coordinates back at the [front of the word suffix](../../src/verifier/prover/tiles.rs#L102 "bits+51").

**Keccak branch.** The [initial query](../../src/verifier/prover/prefix.rs#L80 "prove") splits into instance, one half selector and 11 wire coordinates. The [base round](../../src/verifier/prover/prefix.rs#L60 "Prefix::base+23") returns the saved output and a second state opening. Both join p at tiling with separate random weights. Neither is a ninth image channel.

[State point construction](../../src/verifier/keccak.rs#L81 "state_point") assigns the two bits after the wire coordinates. Each endpoint uses its own wire point and segment challenge h. The instance point is extended with zeros. The component point is the fixed Keccak ID, least significant bit first.

```text
  local column       0 … 10       11       12       13 … X−1
  saved end          wire          0        h        zero
  reduced start      wire         1+h       0        zero
```
