import ZkEvm.Circuit.NodeHash

/-! Memory expansion charges gas at the operation that expands memory.
There is no allowance, pending charge or settlement component. The three
cases are empty range, existing memory and funded growth. They share a
four-argument pure interface, gas, old word count, offset and byte count.
The returned words are remaining gas and the new word count.
Additional circuit outputs are internal zero guards. -/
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

def memoryExpansionDifference (old new : BVExpr 37) : BVExpr 67 :=
  let delta := sub new old
  let sum : BVExpr 38 := .bin (zeroExtend new 1) .add (zeroExtend old 1)
  let product : BVExpr 75 := .bin (zeroExtend delta 38) .mul (zeroExtend sum 37)
  let low : BVExpr 9 := .extract 0 9 old
  let remainder : BVExpr 9 := .bin low .mul low
  let quadratic : BVExpr 66 := .extract 9 66 (.bin product .add (zeroExtend remainder 66))
  let linear : BVExpr 67 := .bin (.shiftLeft (zeroExtend delta 30) (.const (1 : BitVec 8)))
    .add (zeroExtend delta 30)
  .bin linear .add (zeroExtend quadratic 1)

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
    returns := some 2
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
  let cost := memoryExpansionDifference old new
  let charged : BVExpr 68 := sub (zeroExtend (scalarInput 0) 4) (zeroExtend cost 1)
  let gasBorrow : BVExpr 64 := zeroExtend (.extract 67 1 charged) 63
  let growth : BVExpr 64 := zeroExtend
    (.extract 37 1 (sub (zeroExtend new 1) (.bin (zeroExtend old 1) .add (.const 1)))) 63
  let count : BVExpr 256 := .var 3
  let nonempty : BVExpr 1 := .extract 255 1 (.bin count .or (sub (.const 0) count))
  let ⟨_, expr⟩ := packWords [
    .extract 0 64 charged, zeroExtend new 27, gasBorrow, growth,
    zeroExtend (.extract 37 2 memoryWordCount) 62,
    zeroExtend (.un .not nonempty) 63]
  return {
    name := "memory_grow"
    returns := some 2
    circuit := ← lower #[64,64,256,256] expr
    zeroInputs := memoryRanges
    zeroOutputs := (Array.range 256).map (· + 128) }

/-- Exact growth by one word. Inputs are gas, old word count and new
word count. The only product computes o² mod 512 on nine-bit operands.
The caller bounds and authenticates the range that supplied the new count. -/
def memoryGrowOne : Except String NamedCircuit := do
  let old : BVExpr 37 := .extract 0 37 (scalarInput 1)
  let low : BVExpr 9 := .extract 0 9 old
  let remainder : BVExpr 9 := .bin low .mul low
  let numerator : BVExpr 40 := .bin
    (.bin (.shiftLeft (zeroExtend old 3) (.const (1 : BitVec 8))) .add (.const 1))
    .add (zeroExtend remainder 31)
  let cost := add64 (scalarConstant 3) (zeroExtend (.extract 9 31 numerator) 33)
  let charged : BVExpr 65 := sub (zeroExtend (scalarInput 0) 1) (zeroExtend cost 1)
  let guards := [zeroExtend (.extract 64 1 charged) 63,
    .bin (scalarInput 2) .xor (add64 (scalarInput 1) (scalarConstant 1))]
  let ⟨_, expr⟩ := packWords ([.extract 0 64 charged,scalarInput 2] ++ guards)
  return {
    name := "memory_grow_one"
    circuit := ← lower #[64,64,64] expr
    returns := some 2
    zeroInputs := (Array.range 27).map (· + 64 + 37) ++
      (Array.range 27).map (· + 128 + 37)
    zeroOutputs := (Array.range 128).map (· + 128) }

def nonzeroBits {width : Nat} (value : BVExpr width) : BVExpr 1 :=
  .extract (width - 1) 1 (.bin value .or (sub (.const 0) value))

/-- A total charge computation for the exceptional memory path. An
empty range preserves gas. A nonempty range either has the exact
ordinary result or sets failure for an oversized range or gas shortage.
The caller must authenticate the offset before using this failure flag. -/
def memoryQuote : Except String NamedCircuit := do
  let old : BVExpr 37 := .extract 0 37 (scalarInput 1)
  let required := memoryWordCount
  let nonempty := nonzeroBits (.var 3 : BVExpr 256)
  let geometry := BVExpr.bin
    (.bin (nonzeroBits (.extract 42 214 (.var 2 : BVExpr 256))) .or
      (nonzeroBits (.extract 42 214 (.var 3 : BVExpr 256))))
    .or (nonzeroBits (.extract 37 2 required))
  let more : BVExpr 1 := .extract 39 1
    (sub (zeroExtend (zeroExtend old 2) 1) (zeroExtend required 1))
  let grows := BVExpr.bin nonempty .and more
  let cost : BVExpr 67 := .bin
    (memoryExpansionDifference old (.extract 0 37 required))
    .and (.replicate 67 grows rfl)
  let charged : BVExpr 68 := sub (zeroExtend (scalarInput 0) 4) (zeroExtend cost 1)
  let failed := BVExpr.bin (.bin nonempty .and geometry) .or (.extract 67 1 charged)
  let gas := gated (.un .not failed) (.extract 0 64 charged)
  let words := BVExpr.bin (scalarInput 1) .xor
    (gated grows (.bin (scalarInput 1) .xor (zeroExtend required 25)))
  let ⟨_, expr⟩ := packWords [gas,words,zeroExtend failed 63]
  return {
    name := "memory_quote"
    circuit := ← lower #[64,64,256,256] expr
    zeroInputs := (Array.range 27).map (· + 64 + 37) }

def memoryComponents : Except String (Array NamedCircuit) := do
  let mut result ← nodeHashComponents
  result := result.push (← memoryEmpty)
  result := result.push (← memoryWithin)
  result := result.push (← memoryGrow)
  result := result.push (← memoryGrowOne)
  result := result.push (← memoryQuote)
  return result

end ZkEvm.Circuit
