import ZkEvm.Circuit.Components

/-! Full-word copy loop. Alignment chooses the component at construction
time. The per-visit witness contains two source words and one old target
word. Only the source words required by the alignment get ports. -/
set_option autoImplicit false
namespace ZkEvm.Circuit
open Std.Tactic.BVDecide

def nonzero64 (value : BVExpr 64) : BVExpr 1 :=
  .extract 63 1 (.bin value .or (sub (.const 0) value))

def bitMask (bit : BVExpr 1) : BVExpr 64 := .replicate 64 bit rfl

def copyControl (offset : Fin 32) (time source target remaining : PortWord) : Array PortWord :=
  #[constantWord 3, inputWord 0, time, inputWord 2, inputWord 3, source, constantWord offset.val, inputWord 5, target, remaining, inputWord 8, inputWord 24]

def copyMemory (space owner index time : PortWord) (value : Array PortWord) : Array PortWord :=
  #[constantWord 1, space, owner, index, time] ++ value

def chooseWords (selector : Nat) (yes no : Array PortWord) : Array PortWord :=
  (yes.zip no).map fun (a,b) => .select selector a b

def activePort (selector : Nat) (messageWords : Array PortWord) : Array PortWord :=
  messageWords.map fun word => .select selector word (constantWord 0)

def copyFull (offset : Fin 32) : Except String NamedCircuit := do
  let first : BVExpr 256 := .var 9
  let second : BVExpr 256 := .var 10
  let copied : BVExpr 256 := if offset.val = 0 then first else
    .extract (256 - 8 * offset.val) 256 (.append first second rfl)
  let direction : BVExpr 1 := .extract 0 1 (scalarInput 8)
  let delta := sub (scalarConstant 1) (.shiftLeft (scalarInput 8) (.const (1 : BitVec 8)))
  let sourceNext := add64 (scalarInput 4) delta
  let targetNext := add64 (scalarInput 6) delta
  let remaining := sub (scalarInput 7) (scalarConstant 1)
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
    borrow (sub (scalarInput 1) (scalarConstant 1)) (scalarInput 12),
    .bin (borrow (sub (scalarInput 1) (scalarConstant 1)) (scalarInput 14)) .and (bitMask targetActive)] ++
      if offset.val = 0 then [] else [
        carry (scalarInput 4), borrow (sub (scalarInput 1) (scalarConstant 1)) (scalarInput 13)]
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
      activePort 11 (copyMemory (constantWord 0) (inputWord 5) (inputWord 6) (inputWord 23) previousWords)] ++ extraReceive
    sends := #[
      copyControl offset (outputWord 4) (outputWord 5) (outputWord 6) (outputWord 7),
      copyMemory (inputWord 2) (inputWord 3) (inputWord 4) (inputWord 1)
        (chooseWords 9 #[outputWord 0,outputWord 1,outputWord 2,outputWord 3] firstWords),
      activePort 11 (copyMemory (constantWord 0) (inputWord 5) (inputWord 6) (inputWord 1) #[outputWord 0,outputWord 1,outputWord 2,outputWord 3])] ++ extraSend }

/-- One final handler is shared by all alignments and directions. -/
def copyDone : Except String NamedCircuit := do
  let circuit ← lower (Array.replicate 11 64) (scalarInput 0)
  return {
    name := "copy_done"
    circuit
    zeroInputs := (Array.range 64).map (· + 7 * 64)
    receives := #[#[constantWord 3,inputWord 0,inputWord 1,inputWord 2,inputWord 3,inputWord 4,inputWord 10,inputWord 5,inputWord 6,inputWord 7,inputWord 8,inputWord 9]]
    sends := #[#[constantWord 6,inputWord 0,inputWord 9,inputWord 1]] }

/-- The byte tail is shared by MCOPY and immutable-source copies. Its
caller authenticates the source words and supplies zero for missing
bytes. Range checks are included in the circuit. -/
def copyTail : Except String NamedCircuit := do
  let old : BVExpr 256 := .var 0
  let first : BVExpr 256 := .var 1
  let second : BVExpr 256 := .var 2
  let sourceOffset := scalarInput 3
  let targetOffset := scalarInput 4
  let count := scalarInput 5
  let times8 := fun x : BVExpr 64 => BVExpr.shiftLeft x (.const (3 : BitVec 8))
  let leftShift : BVExpr 8 := .extract 0 8 (times8 sourceOffset)
  let rightShift : BVExpr 9 := .extract 0 9 (sub (scalarConstant 256) (times8 sourceOffset))
  let data := BVExpr.bin (.shiftLeft first leftShift) .or (.shiftRight second rightShift)
  let destinationShift : BVExpr 8 := .extract 0 8 (times8 targetOffset)
  let prefixShift : BVExpr 9 := .extract 0 9 (times8 (sub (scalarConstant 32) count))
  let leadingMask : BVExpr 256 := .shiftLeft (.const (~~~(0 : BitVec 256))) prefixShift
  let mask := BVExpr.shiftRight leadingMask destinationShift
  let positioned := BVExpr.shiftRight data destinationShift
  let updated := BVExpr.bin old .xor (.bin (.bin old .xor positioned) .and mask)
  let guards := [
    borrow (scalarConstant 31) sourceOffset, borrow (scalarConstant 31) targetOffset,
    borrow (sub (scalarConstant 32) targetOffset) count]
  let ⟨_, expr⟩ := packWords (wordLimbs updated ++ guards)
  let circuit ← lower #[256,256,256,64,64,64] expr
  return {
    name := "copy_tail"
    circuit
    zeroOutputs := (Array.range (64 * guards.length)).map (· + 256) }

def copyComponents : Except String (Array NamedCircuit) := do
  let mut result ← components
  result := result.push (← copyTail)
  result := result.push (← copyDone)
  for offset in List.finRange 32 do
    result := result.push (← copyFull offset)
  return result

end ZkEvm.Circuit
