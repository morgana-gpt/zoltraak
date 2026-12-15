import ZkEvm.Circuit.NativeHashPrecompiles

/-! Root immutable-input admission for SHA-256 and RIPEMD-160. Affordable
lengths have algorithm-specific canonical bounds; failure authenticates the
full64-bit length. Streaming, compression and output reuse the existing ABI. -/
set_option autoImplicit false
namespace ZkEvm.Circuit
open Std.Tactic.BVDecide

def rootHashLowLength (ripemd : Bool) : BVExpr 64 :=
  if ripemd then zeroExtend (.extract 0 31 (scalarInput 6)) 33
  else zeroExtend (.extract 0 34 (scalarInput 6)) 30

/-- The rounded count and constant products retain every price bit.
RIPEMD's intermediate128·count also fits the34-bit arithmetic carrier. -/
def rootHashPrice (ripemd : Bool) : BVExpr 64 :=
  let wordCharge : BVExpr 34 := if ripemd then
    let rounded : BVExpr 32 := .bin (zeroExtend (.extract 0 31 (scalarInput 6)) 1) .add (.const 31)
    let words : BVExpr 27 := .extract 5 27 rounded
    let wide : BVExpr 34 := zeroExtend words 7
    rippleSubtract (.shiftLeft wide (.const (7 : BitVec 8)))
      (.shiftLeft wide (.const (3 : BitVec 8)))
  else
    let rounded : BVExpr 35 := .bin (zeroExtend (.extract 0 34 (scalarInput 6)) 1) .add (.const 31)
    let words : BVExpr 30 := .extract 5 30 rounded
    let wide : BVExpr 34 := zeroExtend words 4
    .bin (.shiftLeft wide (.const (3 : BitVec 8))) .add
      (.shiftLeft wide (.const (2 : BitVec 8)))
  zeroExtend (.bin wordCharge .add (.const (if ripemd then 600 else 60))) 30

/-- Eight scalar inputs retain the child-entry layout:
run,root frame,clock,gas,immutable owner,full byte address,length,descriptor TS.
Ports bind canonical gas32; normal length is bounded while OOG authenticates
all64 length bits. Discarded private gas bits never enter the message. -/
def rootHashBegin (ripemd fails : Bool) : Except String NamedCircuit := do
  let gas := zeroExtend (.extract 0 32 (scalarInput 3)) 32
  let length := rootHashLowLength ripemd
  let highLength := if ripemd then anyBit (.extract 31 33 (scalarInput 6))
    else anyBit (.extract 34 30 (scalarInput 6))
  let price := rootHashPrice ripemd
  let unaffordable := BVExpr.bin highLength .or (scalarLess gas price)
  let nonempty := anyBit length
  let endpoint : BVExpr 65 := .bin (zeroExtend (scalarInput 5) 1) .add (zeroExtend length 1)
  let ordinary := [add64 (scalarInput 2) (.const 1),scalarSubtract gas price,
    length,gated nonempty (scalarInput 5),.shiftLeft length (.const (3 : BitVec 8)),gas]
  let guards := [carry (scalarInput 2),timestampGuard (scalarInput 7) (scalarInput 2),
    zeroExtend (if fails then .un .not unaffordable else scalarLess gas price) 63] ++
    (if fails then [] else [gated nonempty (zeroExtend (.extract 64 1 endpoint) 63)])
  let ⟨_,expression⟩ := packWords (ordinary ++ guards)
  let descriptor := #[inputWord 4,inputWord 5,
    if fails then inputWord 6 else outputWord 2,constantWord 2]
  return {
    name := s!"native_root_{if ripemd then "ripemd160" else "sha256"}_{if fails then "out_of_gas" else "begin"}"
    circuit := ← lower (Array.replicate 8 64) expression
    receives := #[#[constantWord 30,inputWord 0,inputWord 1,inputWord 2,
      constantWord (if ripemd then 3 else 2),constantWord 0,constantWord 0,outputWord 5,
      constantWord 0,constantWord 0,constantWord 0],
      memory 4 (inputWord 1) (constantWord 0x100) (inputWord 7) descriptor]
    sends := #[memory 4 (inputWord 1) (constantWord 0x100) (inputWord 2) descriptor] ++
      (if fails then #[#[constantWord 16,inputWord 0,inputWord 1,outputWord 0,
        constantWord 2,constantWord 0,constantWord 0,constantWord 0,constantWord 0]]
      else #[#[constantWord 66,inputWord 0,inputWord 1,outputWord 0,
        constantWord (if ripemd then 3 else 2),outputWord 1,constantWord 2,inputWord 4,
        outputWord 3,outputWord 2,outputWord 4,constantWord 0] ++ nativeHashInitialState ripemd])
    zeroOutputs := (Array.range (64 * guards.length)).map (· + 64 * ordinary.length) }

def rootHashPrecompileWorkers : Except String (Array NamedCircuit) := do
  return #[← rootHashBegin false false,← rootHashBegin false true,
    ← rootHashBegin true false,← rootHashBegin true true]

end ZkEvm.Circuit
