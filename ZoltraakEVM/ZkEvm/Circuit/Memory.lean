import ZkEvm.Circuit.NodeHash

/-! Immediate memory charging for the message profile initialGas < 2^32.
Paid extents use 21 bits and affordable byte ranges use 26 bits. Gas uses
32 bits inside a 64-bit port carrier. Empty ranges retain arbitrary offsets. -/
set_option autoImplicit false
namespace ZkEvm.Circuit
open Std.Tactic.BVDecide

/-- C(2^21) = 3*2^21 + 2^33 exceeds the complete admitted gas budget. -/
def memoryWordCount : BVExpr 23 :=
  let offset : BVExpr 28 := zeroExtend (.extract 0 26 (.var 2 : BVExpr 256)) 2
  let count : BVExpr 28 := zeroExtend (.extract 0 26 (.var 3 : BVExpr 256)) 2
  .extract 5 23 (.bin (.bin offset .add count) .add (.const 31))

def memoryGasBounds : Array Nat := (Array.range 32).map (· + 32)
def memoryExtentBounds : Array Nat := (Array.range 43).map (· + 64 + 21)
def memoryRanges : Array Nat := memoryGasBounds ++ memoryExtentBounds ++
  (Array.range 230).map (· + 128 + 26) ++
  (Array.range 230).map (· + 384 + 26)

def memoryGas : BVExpr 64 := zeroExtend (.extract 0 32 (scalarInput 0)) 32

/-- The frame constructor binds its initial gas to this checked identity.
The complete frame-entry driver remains a separate integration obligation. -/
def frameGasAdmit : Except String NamedCircuit := do
  return {
    name := "frame_gas_admit"
    circuit := ← lower #[64] (scalarInput 0)
    zeroInputs := memoryGasBounds }

/-- Compress integer summands modulo 512 without propagating a carry through
all nine positions. For a, b and c the two outputs are a xor b xor c and
2 * majority(a,b,c), whose sum equals a+b+c modulo 512. -/
private def memorySquareCompress (summands : Array (BVExpr 9)) : Array (BVExpr 9) := Id.run do
  let mut next := #[]
  for index in [:summands.size / 3] do
    let first := summands[3 * index]?.getD (.const 0)
    let second := summands[3 * index + 1]?.getD (.const 0)
    let third := summands[3 * index + 2]?.getD (.const 0)
    let firstXorSecond := BVExpr.bin first .xor second
    let sum := BVExpr.bin firstXorSecond .xor third
    let majority := BVExpr.bin first .xor
      (.bin firstXorSecond .and (.bin first .xor third))
    next := next.push sum |>.push (.shiftLeft majority (.const (1 : BitVec 8)))
  for index in [3 * (summands.size / 3):summands.size] do
    next := next.push (summands[index]?.getD (.const 0))
  return next

/-- Integer square modulo 512. The diagonal bit i contributes at 2i;
each unordered off-diagonal pair i<j contributes at i+j+1. Contributions
at position 9 or above vanish. This uses sixteen distinct pair products,
then compresses their five disjoint-position rows before one ripple sum. -/
def memorySquareRemainder (low : BVExpr 9) : BVExpr 9 := Id.run do
  let mut diagonals : BVExpr 9 := .const 0
  for index in [:5] do
    diagonals := .bin diagonals .xor
      (.shiftLeft (zeroExtend (.extract index 1 low) 8) (.const (.ofNat 8 (2 * index))))
  let mut summands := #[diagonals]
  for firstIndex in [:4] do
    let mut summand : BVExpr 9 := .const 0
    for secondIndex in [firstIndex + 1:8 - firstIndex] do
      let pair := BVExpr.bin (.extract firstIndex 1 low) .and (.extract secondIndex 1 low)
      summand := .bin summand .xor (.shiftLeft (zeroExtend pair 8)
        (.const (.ofNat 8 (firstIndex + secondIndex + 1))))
    summands := summands.push summand
  for _ in [:3] do
    summands := memorySquareCompress summands
  return (rippleAdd (summands[0]?.getD (.const 0)) (summands[1]?.getD (.const 0))).1

/-- Exact 21-by-22-bit product in a 43-bit result. The 21 shifted partial
products are reduced by five balanced rounds (21,11,6,3,2,1 summands), using
an affine ripple sum in each pair. This avoids the bitblaster's conditional
whole-width additions and the larger affine fanout of a sequential sum. -/
def memoryExpansionProduct (extentDifference : BVExpr 21) (extentSum : BVExpr 22) :
    BVExpr 43 := Id.run do
  let mut summands : Array (BVExpr 43) := (Array.range 21).map fun index =>
    .shiftLeft (.bin (zeroExtend extentSum 21) .and
      (.replicate 43 (.extract index 1 extentDifference) rfl))
      (.const (.ofNat 8 index))
  for _ in [:5] do
    let mut next : Array (BVExpr 43) := #[]
    for index in [:summands.size / 2] do
      next := next.push (rippleAdd
        (summands[2 * index]?.getD (.const 0))
        (summands[2 * index + 1]?.getD (.const 0))).1
    if summands.size % 2 = 1 then
      next := next.push (summands[summands.size - 1]?.getD (.const 0))
    summands := next
  return summands[0]?.getD (.const 0)

/-- For n >= o, use d=n-o and r=o^2 mod 512. The product is 21x22
bits; the nine-bit remainder does not need a full square. -/
def memoryExpansionDifference (old new : BVExpr 21) : BVExpr 35 :=
  let delta := rippleSubtract new old
  let sum : BVExpr 22 := .bin (zeroExtend new 1) .add (zeroExtend old 1)
  let product := memoryExpansionProduct delta sum
  let low : BVExpr 9 := .extract 0 9 old
  let remainder := memorySquareRemainder low
  let quadratic : BVExpr 34 := .extract 9 34 (.bin product .add (zeroExtend remainder 34))
  let linear : BVExpr 35 := .bin (.shiftLeft (zeroExtend delta 14) (.const (1 : BitVec 8)))
    .add (zeroExtend delta 14)
  .bin linear .add (zeroExtend quadratic 1)

def memoryEmpty : Except String NamedCircuit := do
  let ⟨_, expr⟩ := packWords [memoryGas,scalarInput 1]
  return {
    name := "memory_empty"
    circuit := ← lower #[64,64,256,256] expr
    zeroInputs := memoryGasBounds ++ memoryExtentBounds ++
      (Array.range 256).map (· + 384) }

def memoryWithin : Except String NamedCircuit := do
  let old : BVExpr 23 := zeroExtend (.extract 0 21 (scalarInput 1)) 2
  let guards := [zeroExtend (unsignedLess old memoryWordCount) 63,
    zeroExtend (.un .not (anyBit (.extract 0 26 (.var 3 : BVExpr 256)))) 63]
  let ⟨_, expr⟩ := packWords ([memoryGas,scalarInput 1] ++ guards)
  return {
    name := "memory_within"
    returns := some 2
    circuit := ← lower #[64,64,256,256] expr
    zeroInputs := memoryRanges
    zeroOutputs := (Array.range 128).map (· + 128) }

/-- Full exact cost and affordability are checked before returning gas.
The 35-bit cost can exceed the 32-bit budget; those high bits are kept. -/
def memoryGrow : Except String NamedCircuit := do
  let old : BVExpr 21 := .extract 0 21 (scalarInput 1)
  let new : BVExpr 21 := .extract 0 21 memoryWordCount
  let cost := zeroExtend (memoryExpansionDifference old new) 29
  let guards := [borrow memoryGas cost,
    zeroExtend (.un .not (unsignedLess old new)) 63,
    zeroExtend (.extract 21 2 memoryWordCount) 62,
    zeroExtend (.un .not (anyBit (.extract 0 26 (.var 3 : BVExpr 256)))) 63]
  let ⟨_, expr⟩ := packWords ([scalarSubtract memoryGas cost,zeroExtend new 43] ++ guards)
  return {
    name := "memory_grow"
    returns := some 2
    circuit := ← lower #[64,64,256,256] expr
    zeroInputs := memoryRanges
    zeroOutputs := (Array.range 256).map (· + 128) }

/-- Exact one-word growth. Its only product is the nine-bit square. -/
def memoryGrowOne : Except String NamedCircuit := do
  let old : BVExpr 21 := .extract 0 21 (scalarInput 1)
  let low : BVExpr 9 := .extract 0 9 old
  let remainder := memorySquareRemainder low
  let numerator : BVExpr 24 := .bin
    (.bin (.shiftLeft (zeroExtend old 3) (.const (1 : BitVec 8))) .add (.const 1))
    .add (zeroExtend remainder 15)
  let cost := add64 (scalarConstant 3) (zeroExtend (.extract 9 15 numerator) 49)
  let guards := [borrow memoryGas cost,
    .bin (scalarInput 2) .xor (add64 (scalarInput 1) (scalarConstant 1))]
  let ⟨_, expr⟩ := packWords ([scalarSubtract memoryGas cost,scalarInput 2] ++ guards)
  return {
    name := "memory_grow_one"
    circuit := ← lower #[64,64,64] expr
    returns := some 2
    zeroInputs := memoryGasBounds ++ memoryExtentBounds ++
      (Array.range 43).map (· + 128 + 21)
    zeroOutputs := (Array.range 128).map (· + 128) }

def nonzeroBits {width : Nat} (value : BVExpr width) : BVExpr 1 := anyBit value

/-- Total charge computation for exceptional paths. It classifies oversized
nonempty ranges before their truncated geometry can be used successfully.
An empty range never constrains the original 256-bit offset. -/
def memoryQuote : Except String NamedCircuit := do
  let old : BVExpr 21 := .extract 0 21 (scalarInput 1)
  let required := memoryWordCount
  let nonempty := anyBit (.var 3 : BVExpr 256)
  let geometry := BVExpr.bin
    (.bin (anyBit (.extract 26 230 (.var 2 : BVExpr 256))) .or
      (anyBit (.extract 26 230 (.var 3 : BVExpr 256))))
    .or (anyBit (.extract 21 2 required))
  let more := unsignedLess (zeroExtend old 2) required
  let grows := BVExpr.bin nonempty .and more
  let cost : BVExpr 64 := zeroExtend (.bin
    (memoryExpansionDifference old (.extract 0 21 required))
    .and (.replicate 35 grows rfl)) 29
  let failed := BVExpr.bin (.bin nonempty .and geometry) .or (scalarLess memoryGas cost)
  let gas := gated (.un .not failed) (scalarSubtract memoryGas cost)
  let words := BVExpr.bin (scalarInput 1) .xor
    (gated grows (.bin (scalarInput 1) .xor (zeroExtend required 41)))
  let ⟨_, expr⟩ := packWords [gas,words,zeroExtend failed 63]
  return {
    name := "memory_quote"
    circuit := ← lower #[64,64,256,256] expr
    zeroInputs := memoryGasBounds ++ memoryExtentBounds }

def memoryComponents : Except String (Array NamedCircuit) := do
  let mut result ← nodeHashComponents
  result := result.push (← frameGasAdmit)
  result := result.push (← memoryEmpty)
  result := result.push (← memoryWithin)
  result := result.push (← memoryGrow)
  result := result.push (← memoryGrowOne)
  result := result.push (← memoryQuote)
  return result

end ZkEvm.Circuit
