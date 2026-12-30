import ZkEvm.Circuit.ModexpEngine
open ZkEvm.Circuit
open Std.Tactic.BVDecide

private def nativeHead : Except String NamedCircuit := do
  let packed := scalarInput 7
  let index : BVExpr 6 := .extract 1 6 packed
  let modulusWidth : BVExpr 6 := .extract 16 6 packed
  let shift : BVExpr 8 := .extract 0 8 (scalarInput 13)
  let mut indicators : Array (BVExpr 1) := #[.const 1]
  for bit in [:8] do
    let selector : BVExpr 1 := .extract bit 1 shift
    let yes := indicators.map (fun indicator => BVExpr.bin indicator .and selector)
    let no := (indicators.zip yes).map (fun pair => BVExpr.bin pair.1 .xor pair.2)
    indicators := no ++ yes
  let factor : BVExpr 256 := (List.range 256).foldl (fun word position =>
    .bin word .xor (.un (.rotateLeft position) (zeroExtend (indicators.getD position (.const 0)) 255))) (.const 0)
  let aligned : BVExpr 256 := .append (.const (1 : BitVec 1))
    (.extract 0 255 (keccakSliceInputWord 14)) rfl
  let ordinary := [add64 (scalarInput 2) (.const 1),
    modexpExponentPacked (.const 1) index (.const 0) modulusWidth (.const 7),
    modexpExponentPacked (.const 0) index (zeroExtend (.un .not shift) 1) modulusWidth (.const 7),
    zeroExtend (.append (.const (1 : BitVec 3)) index rfl : BVExpr 9) 55] ++
    wordLimbs (.shiftLeft aligned (.const (1 : BitVec 8))) ++ wordLimbs factor ++ wordLimbs aligned
  let record := fun time => memory 0 (inputWord 1) (outputWord 3) time (laneInputs 8 4)
  modexpComponent "native_modexp_exponent_head" 18 ordinary
    [carry (scalarInput 2),timestampGuard (scalarInput 12) (scalarInput 2),
      zeroExtend (unsignedLess (.const 31) index) 63]
    #[#[constantWord 137,inputWord 0,inputWord 1,inputWord 2] ++
      Array.replicate 4 (constantWord 0) ++ #[outputWord 1],record (inputWord 12)]
    #[#[constantWord 137,inputWord 0,inputWord 1,outputWord 0] ++ laneOutputs 4 4 ++ #[outputWord 2],record (inputWord 2)]
    #[⟨"integer_mul256_wide",laneInputs 8 4 ++ laneOutputs 8 4,
      laneOutputs 12 4 ++ Array.replicate 4 (constantWord 0)⟩]

def main (args : List String) : IO Unit := do
  let [path] := args | throw (IO.userError "expected output path")
  let component ← match nativeHead with
    | .ok component => pure component
    | .error reason => throw (IO.userError reason)
  IO.FS.writeFile path ((Lean.toJson #[component]).compress ++ "\n")
