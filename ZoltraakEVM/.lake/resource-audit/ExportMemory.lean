import ZkEvm.Circuit.Memory
open ZkEvm.Circuit Std.Tactic.BVDecide
set_option maxRecDepth 100000
set_option maxHeartbeats 10000000

def carrySaveRound {width : Nat} (rows : Array (BVExpr width)) : Array (BVExpr width) := Id.run do
  let mut next := #[]
  for i in [:rows.size / 3] do
    let a := (rows[3*i]?.getD (.const 0))
    let b := (rows[3*i+1]?.getD (.const 0))
    let c := (rows[3*i+2]?.getD (.const 0))
    let ab := BVExpr.bin a .xor b
    let sum := BVExpr.bin ab .xor c
    let majority := BVExpr.bin a .xor (.bin ab .and (.bin a .xor c))
    let carry := BVExpr.shiftLeft majority (.const (1 : BitVec 8))
    next := next.push sum |>.push carry
  for i in [3 * (rows.size / 3):rows.size] do
    next := next.push (rows[i]?.getD (.const 0))
  return next

def carrySaveSum {width : Nat} (initial : Array (BVExpr width)) : BVExpr width := Id.run do
  let mut rows := initial
  for _ in [:initial.size] do
    if rows.size > 2 then rows := carrySaveRound rows
  return (rippleAdd (rows[0]?.getD (.const 0)) (rows[1]?.getD (.const 0))).1

def memoryProductCSA (delta : BVExpr 21) (sum : BVExpr 22) : BVExpr 43 :=
  carrySaveSum ((Array.range 21).map fun i =>
    .shiftLeft (.bin (zeroExtend sum 21) .and (.replicate 43 (.extract i 1 delta) rfl))
      (.const (.ofNat 8 i)))

def memoryProductRipple (delta : BVExpr 21) (sum : BVExpr 22) : BVExpr 43 := Id.run do
  let mut result : BVExpr 43 := .const 0
  for i in [:21] do
    let row : BVExpr 43 := .shiftLeft
      (.bin (zeroExtend sum 21) .and (.replicate 43 (.extract i 1 delta) rfl))
      (.const (.ofNat 8 i))
    result := (rippleAdd result row).1
  return result

def memoryProductBalanced (delta : BVExpr 21) (sum : BVExpr 22) : BVExpr 43 := Id.run do
  let mut rows : Array (BVExpr 43) := ((Array.range 21).map fun i =>
    .shiftLeft (.bin (zeroExtend sum 21) .and (.replicate 43 (.extract i 1 delta) rfl))
      (.const (.ofNat 8 i)))
  for _ in [:5] do
    let mut next : Array (BVExpr 43) := #[]
    for i in [:rows.size / 2] do
      next := next.push (rippleAdd (rows[2*i]?.getD (.const 0))
        (rows[2*i+1]?.getD (.const 0))).1
    if rows.size % 2 = 1 then next := next.push (rows[rows.size-1]?.getD (.const 0))
    rows := next
  return rows[0]?.getD (.const 0)

def squareMod512CSA (low : BVExpr 9) : BVExpr 9 :=
  carrySaveSum ((Array.range 9).map fun i =>
    .shiftLeft (.bin low .and (.replicate 9 (.extract i 1 low) rfl))
      (.const (.ofNat 8 i)))

/-- Exact integer square: diagonals contribute at 2i, off-diagonal pairs at i+j+1. -/
def squareMod512Symmetric (low : BVExpr 9) : BVExpr 9 := Id.run do
  let mut rows : Array (BVExpr 9) := #[]
  let mut diagonals : BVExpr 9 := .const 0
  for i in [:5] do
    diagonals := .bin diagonals .xor (.shiftLeft (zeroExtend (.extract i 1 low) 8)
      (.const (.ofNat 8 (2*i))))
  rows := rows.push diagonals
  for i in [:4] do
    let mut summand : BVExpr 9 := .const 0
    for j in [i+1:8-i] do
      let bit := BVExpr.bin (.extract i 1 low) .and (.extract j 1 low)
      summand := .bin summand .xor (.shiftLeft (zeroExtend bit 8) (.const (.ofNat 8 (i+j+1))))
    rows := rows.push summand
  return carrySaveSum rows

def expansionCandidate (which : Nat) (old new : BVExpr 21) : BVExpr 35 :=
  let delta := rippleSubtract new old
  let sum : BVExpr 22 := .bin (zeroExtend new 1) .add (zeroExtend old 1)
  let product : BVExpr 43 := if which < 3 then memoryProductCSA delta sum
    else if which = 4 then memoryProductRipple delta sum
    else if which = 5 then memoryProductBalanced delta sum
    else .bin (zeroExtend delta 22) .mul (zeroExtend sum 21)
  let low : BVExpr 9 := .extract 0 9 old
  let remainder : BVExpr 9 := if which = 0 then .bin low .mul low
    else if which = 1 then squareMod512CSA low else squareMod512Symmetric low
  let quadratic : BVExpr 34 := .extract 9 34 (.bin product .add (zeroExtend remainder 34))
  let linear : BVExpr 35 := .bin (.shiftLeft (zeroExtend delta 14) (.const (1 : BitVec 8)))
    .add (zeroExtend delta 14)
  .bin linear .add (zeroExtend quadratic 1)

def growCandidate (which : Nat) : Except String NamedCircuit := do
  let old : BVExpr 21 := .extract 0 21 (scalarInput 1)
  let new : BVExpr 21 := .extract 0 21 memoryWordCount
  let cost := zeroExtend (expansionCandidate which old new) 29
  let guards := [borrow memoryGas cost,
    zeroExtend (.un .not (unsignedLess old new)) 63,
    zeroExtend (.extract 21 2 memoryWordCount) 62,
    zeroExtend (.un .not (anyBit (.extract 0 26 (.var 3 : BVExpr 256)))) 63]
  let ⟨_, expr⟩ := packWords ([scalarSubtract memoryGas cost,zeroExtend new 43] ++ guards)
  return {
    name := s!"memory_grow_candidate_{which}"
    returns := some 2
    circuit := ← lower #[64,64,256,256] expr
    zeroInputs := memoryRanges
    zeroOutputs := (Array.range 256).map (· + 128) }

def squareCandidate (which : Nat) : Except String NamedCircuit := do
  let low : BVExpr 9 := .extract 0 9 (scalarInput 0)
  let expr : BVExpr 9 := if which = 0 then .bin low .mul low
    else if which = 1 then squareMod512CSA low else squareMod512Symmetric low
  return {
    name := s!"memory_square_candidate_{which}"
    circuit := ← lower #[64] (zeroExtend expr 55) }

def main (args : List String) : IO Unit := do
  let [path] := args | throw (IO.userError "expected output path")
  let defs ← match (do
    let mut result := #[← memoryGrow,← memoryGrowOne,← memoryQuote]
    for which in [:6] do result := result.push (← growCandidate which)
    for which in [:3] do result := result.push (← squareCandidate which)
    pure result : Except String (Array NamedCircuit)) with
    | .ok defs => pure defs
    | .error reason => throw (IO.userError reason)
  IO.FS.writeFile path ((Lean.toJson defs).compress ++ "\n")
