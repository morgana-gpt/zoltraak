import ZkEvm.Circuit.NodeHash

/-! Memory expansion charges gas at the operation that expands memory.
There is no allowance, pending charge or settlement component. The three
cases are empty range, existing memory and funded growth. They share a
four-argument pure interface, gas, old word count, offset and byte count.
The first two returned words are remaining gas and the new word count.
Additional output words are constrained zero guards. -/
set_option autoImplicit false
namespace ZkEvm.Circuit
open Std.Tactic.BVDecide

/-- On a funded path the memory word count fits 37 bits. Indeed,
C(2^37) = 3·2^37 + 2^65 exceeds every 64-bit gas budget. -/
def memoryWordCount : BVExpr 39 :=
  let offset : BVExpr 44 := zeroExtend (.extract 0 42 (.var 2 : BVExpr 256)) 2
  let count : BVExpr 44 := zeroExtend (.extract 0 42 (.var 3 : BVExpr 256)) 2
  .extract 5 39 (.bin (.bin offset .add count) .add (.const 31))

def memoryRanges : Array Nat :=
  (Array.range 27).map (· + 64 + 37) ++
  (Array.range 214).map (· + 128 + 42) ++
  (Array.range 214).map (· + 384 + 42)

def memoryEmpty : Except String NamedCircuit := do
  let ⟨_, expr⟩ := packWords [scalarInput 0, scalarInput 1]
  return {
    name := "memory_empty"
    circuit := ← lower #[64,64,256,256] expr
    zeroInputs := (Array.range 256).map (· + 384) }

def memoryWithin : Except String NamedCircuit := do
  let old : BVExpr 39 := zeroExtend (.extract 0 37 (scalarInput 1)) 2
  let guard : BVExpr 64 := zeroExtend
    (.extract 39 1 (sub (zeroExtend old 1) (zeroExtend memoryWordCount 1))) 63
  let count : BVExpr 256 := .var 3
  let nonempty : BVExpr 1 := .extract 255 1 (.bin count .or (sub (.const 0) count))
  let ⟨_, expr⟩ := packWords [scalarInput 0, scalarInput 1,guard,
    zeroExtend (.un .not nonempty) 63]
  return {
    name := "memory_within"
    circuit := ← lower #[64,64,256,256] expr
    zeroInputs := memoryRanges
    zeroOutputs := (Array.range 128).map (· + 128) }

/-- Compute the difference of the two rounded quadratic costs with one
wide product. For n ≥ o, put d = n-o and r = o² mod 512. Then
C(n)-C(o) = 3d + (d(n+o)+r)/512. The remainder uses only nine bits.
The 68-bit subtraction rejects unaffordable costs before truncation. -/
def memoryGrow : Except String NamedCircuit := do
  let old : BVExpr 37 := .extract 0 37 (scalarInput 1)
  let new : BVExpr 37 := .extract 0 37 memoryWordCount
  let delta := sub new old
  let sum : BVExpr 38 := .bin (zeroExtend new 1) .add (zeroExtend old 1)
  let product : BVExpr 75 := .bin (zeroExtend delta 38) .mul (zeroExtend sum 37)
  let low : BVExpr 9 := .extract 0 9 old
  let remainder : BVExpr 9 := .bin low .mul low
  let quadratic : BVExpr 66 := .extract 9 66 (.bin product .add (zeroExtend remainder 66))
  let linear : BVExpr 67 := .bin (.shiftLeft (zeroExtend delta 30) (.const (1 : BitVec 8)))
    .add (zeroExtend delta 30)
  let cost : BVExpr 67 := .bin linear .add (zeroExtend quadratic 1)
  let charged : BVExpr 68 := sub (zeroExtend (scalarInput 0) 4) (zeroExtend cost 1)
  let funded : BVExpr 64 := zeroExtend (.extract 67 1 charged) 63
  let growth : BVExpr 64 := zeroExtend
    (.extract 37 1 (sub (zeroExtend new 1) (.bin (zeroExtend old 1) .add (.const 1)))) 63
  let count : BVExpr 256 := .var 3
  let nonempty : BVExpr 1 := .extract 255 1 (.bin count .or (sub (.const 0) count))
  let ⟨_, expr⟩ := packWords [
    .extract 0 64 charged, zeroExtend new 27, funded, growth,
    zeroExtend (.extract 37 2 memoryWordCount) 62,
    zeroExtend (.un .not nonempty) 63]
  return {
    name := "memory_grow"
    circuit := ← lower #[64,64,256,256] expr
    zeroInputs := memoryRanges
    zeroOutputs := (Array.range 256).map (· + 128) }

def memoryComponents : Except String (Array NamedCircuit) := do
  let mut result ← nodeHashComponents
  result := result.push (← memoryEmpty)
  result := result.push (← memoryWithin)
  result := result.push (← memoryGrow)
  return result

end ZkEvm.Circuit
