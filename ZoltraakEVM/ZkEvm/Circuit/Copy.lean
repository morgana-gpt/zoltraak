import ZkEvm.Circuit.Components

/-! Full-word copy loop. Alignment chooses the component at construction
time. The per-visit witness contains two source words and one old target
word. Only the source words required by the alignment get ports. -/
set_option autoImplicit false
namespace ZkEvm.Circuit
open Std.Tactic.BVDecide

def nonzero64 (value : BVExpr 64) : BVExpr 1 :=
  anyBit value

def bitMask (bit : BVExpr 1) : BVExpr 64 := .replicate 64 bit rfl

def copyControl (offset : Fin 32) (time source target remaining : PortWord) : Array PortWord :=
  #[constantWord 3, inputWord 0, time, inputWord 2, inputWord 3, source, constantWord offset.val, inputWord 5, target, remaining, inputWord 8, inputWord 24]

def copyMemory (space owner index time : PortWord) (value : Array PortWord) : Array PortWord :=
  #[constantWord 1, space, owner, index, time] ++ value

def chooseWords (selector : Nat) (yes no : Array PortWord) : Array PortWord :=
  (yes.zip no).map fun (a,b) => .select selector a b

def copyFull (offset : Fin 32) : Except String NamedCircuit := do
  let first : BVExpr 256 := .var 9
  let second : BVExpr 256 := .var 10
  let copied : BVExpr 256 := if offset.val = 0 then first else
    .extract (256 - 8 * offset.val) 256 (.append first second rfl)
  let direction : BVExpr 1 := .extract 0 1 (scalarInput 8)
  let delta := scalarSubtract (scalarConstant 1) (.shiftLeft (scalarInput 8) (.const (1 : BitVec 8)))
  let sourceNext := add64 (scalarInput 4) delta
  let targetNext := add64 (scalarInput 6) delta
  let remaining := scalarSubtract (scalarInput 7) (scalarConstant 1)
  let same := fun index : BVExpr 64 => BVExpr.un .not (nonzero64
    (.bin (scalarInput 2) .or (.bin (.bin (scalarInput 3) .xor (scalarInput 5)) .or (.bin index .xor (scalarInput 6)))))
  let aliasFirst := same (scalarInput 4)
  let aliasSecond : BVExpr 1 := if offset.val = 0 then .const 0 else same (add64 (scalarInput 4) (scalarConstant 1))
  let targetActive := BVExpr.un .not (.bin aliasFirst .or aliasSecond)
  let ordinary := wordLimbs copied ++ [
    add64 (scalarInput 1) (scalarConstant 1), sourceNext, targetNext, remaining, add64 (scalarInput 4) (scalarConstant 1), zeroExtend aliasFirst 63, zeroExtend aliasSecond 63, zeroExtend targetActive 63]
  let more := bitMask (nonzero64 remaining)
  let backward := bitMask direction
  let forward : BVExpr 64 := .un .not backward
  let guardIndex := fun index : BVExpr 64 =>
    BVExpr.bin (.bin (.bin (carry index) .and forward) .or
      (.bin (borrow index (scalarConstant 1)) .and backward)) .and more
  let guards := [
    carry (scalarInput 1), borrow (scalarInput 1) (scalarConstant 1), borrow (scalarInput 7) (scalarConstant 1),
    zeroExtend (.un .not (.bin
      (.bin (.un .not (nonzero64 (scalarInput 2))) .or
        (.un .not (nonzero64 (.bin (scalarInput 2) .xor (scalarConstant 2)))))
      .or (.un .not (nonzero64 (.bin (scalarInput 2) .xor (scalarConstant 5)))))) 63,
    guardIndex (scalarInput 4), guardIndex (scalarInput 6),
    timestampGuard (scalarInput 12) (scalarInput 1),
    .bin (timestampGuard (scalarInput 14) (scalarInput 1)) .and (bitMask targetActive)] ++
      if offset.val = 0 then [] else [
        carry (scalarInput 4), timestampGuard (scalarInput 13) (scalarInput 1)]
  let ⟨_, expr⟩ := packWords (ordinary ++ guards)
  let circuit ← lower #[64,64,64,64,64,64,64,64,64,256,256,256,64,64,64,64] expr
  let firstWords := #[inputWord 9,inputWord 10,inputWord 11,inputWord 12]
  let secondWords := #[inputWord 13,inputWord 14,inputWord 15,inputWord 16]
  let previousWords := #[inputWord 17,inputWord 18,inputWord 19,inputWord 20]
  let extraReceive := if offset.val = 0 then #[] else #[
    copyMemory (inputWord 2) (inputWord 3) (outputWord 8) (inputWord 22) secondWords]
  let extraSend := if offset.val = 0 then #[] else #[
    copyMemory (inputWord 2) (inputWord 3) (outputWord 8) (inputWord 1)
      (chooseWords 10 #[outputWord 0,outputWord 1,outputWord 2,outputWord 3] secondWords)]
  return {
    name := s!"copy_full_{offset.val}"
    circuit
    zeroInputs := (Array.range 63).map (· + 8 * 64 + 1)
    zeroOutputs := (Array.range (64 * guards.length)).map (· + 64 * ordinary.length)
    receives := #[
      copyControl offset (inputWord 1) (inputWord 4) (inputWord 6) (inputWord 7),
      copyMemory (inputWord 2) (inputWord 3) (inputWord 4) (inputWord 21) firstWords,
      copyMemory (constantWord 0) (inputWord 5) (inputWord 6) (inputWord 23) previousWords] ++ extraReceive
    sends := #[
      copyControl offset (outputWord 4) (outputWord 5) (outputWord 6) (outputWord 7),
      copyMemory (inputWord 2) (inputWord 3) (inputWord 4) (inputWord 1)
        (chooseWords 9 #[outputWord 0,outputWord 1,outputWord 2,outputWord 3] firstWords),
      copyMemory (constantWord 0) (inputWord 5) (inputWord 6)
        (.select 11 (inputWord 1) (inputWord 23))
        (chooseWords 11 #[outputWord 0,outputWord 1,outputWord 2,outputWord 3] previousWords)] ++ extraSend }

/-- One final handler is shared by all alignments and directions. -/
def copyDone : Except String NamedCircuit := do
  let circuit ← lower (Array.replicate 11 64) (scalarInput 0)
  return {
    name := "copy_done"
    circuit
    zeroInputs := (Array.range 64).map (· + 7 * 64)
    receives := #[#[constantWord 3,inputWord 0,inputWord 1,inputWord 2,inputWord 3,inputWord 4,inputWord 10,inputWord 5,inputWord 6,inputWord 7,inputWord 8,inputWord 9]]
    sends := #[#[constantWord 6,inputWord 0,inputWord 9,inputWord 1]] }

/-- A big-endian window beginning at one of the first word's 32 bytes.
One funnel shift shares the word-boundary selection. -/
def copyWordWindow (first second : BVExpr 256) (offset : BVExpr 5) : BVExpr 256 :=
  let shift : BVExpr 8 := .append offset (.const (0 : BitVec 3)) rfl
  .extract 256 256 (.shiftLeft (.append first second rfl : BVExpr 512) shift)

/-- The first `count` bytes are one and the remaining bytes are zero.
The checked domain is 0 <= count <= 32. -/
def copyByteMask (count : BVExpr 6) : BVExpr 256 :=
  let shift : BVExpr 9 := .append count (.const (0 : BitVec 3)) rfl
  .un .not (.shiftRight (.const (~~~(0 : BitVec 256))) shift)

/-- Replace `count` bytes of one target word. Only `valid` source bytes
are copied; the rest of that target interval is filled with zero.
The caller checks valid <= count and targetOffset + count <= 32. -/
def copyFragmentValue (old first second : BVExpr 256)
    (sourceOffset targetOffset : BVExpr 5) (count valid : BVExpr 6) : BVExpr 256 :=
  let window := copyWordWindow first second sourceOffset
  let data := BVExpr.bin window .and (copyByteMask valid)
  let shift : BVExpr 8 := .append targetOffset (.const (0 : BitVec 3)) rfl
  let positioned := BVExpr.shiftRight data shift
  let mask := BVExpr.shiftRight (copyByteMask count) shift
  .bin old .xor (.bin (.bin old .xor positioned) .and mask)

/-- Pure one-word fragment. The resource worker also supports a shorter
valid source prefix; this helper copies exactly `count` source bytes. -/
def copyTail : Except String NamedCircuit := do
  let old : BVExpr 256 := .var 0
  let first : BVExpr 256 := .var 1
  let second : BVExpr 256 := .var 2
  let sourceOffset : BVExpr 5 := .extract 0 5 (scalarInput 3)
  let targetOffset : BVExpr 5 := .extract 0 5 (scalarInput 4)
  let count : BVExpr 6 := .extract 0 6 (scalarInput 5)
  let endOffset : BVExpr 7 := .bin (zeroExtend targetOffset 2) .add (zeroExtend count 1)
  let updated := copyFragmentValue old first second sourceOffset targetOffset count count
  let guards := [zeroExtend (unsignedLess (.const 32) endOffset) 63]
  let ⟨_, expr⟩ := packWords (wordLimbs updated ++ guards)
  let circuit ← lower #[256,256,256,64,64,64] expr
  return {
    name := "copy_tail"
    circuit
    returns := some 4
    zeroInputs := (Array.range 59).map (· + 12 * 64 + 5) ++
      (Array.range 59).map (· + 13 * 64 + 5) ++
      (Array.range 58).map (· + 14 * 64 + 6)
    zeroOutputs := (Array.range (64 * guards.length)).map (· + 256) }

def copyResourceComponents : Except String (Array NamedCircuit) := do
  let mut result := #[]
  result := result.push (← copyTail)
  result := result.push (← copyDone)
  for offset in List.finRange 32 do
    result := result.push (← copyFull offset)
  return result

def copyComponents : Except String (Array NamedCircuit) := do
  return (← components) ++ (← copyResourceComponents)

end ZkEvm.Circuit
