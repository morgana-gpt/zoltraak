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

/-- The full-word cursor packs a 3-bit namespace, 5-bit byte offset,
21-bit target index, 21-bit remaining count and 1-bit direction into its
sixth payload word. The other
payloads keep the complete run, clock, source owner/index, target owner and
ticket. This constructor is internal to full-word loop bodies. -/
def copyControl (time source packed : PortWord) : Array PortWord :=
  #[constantWord 3,inputWord 0,time,inputWord 3,source,inputWord 5,packed,inputWord 24]

/-- Low-to-high layout: namespace[0:3], offset[3:8], target[8:29],
remaining[29:50], backward[50:51]; the top thirteen bits are zero. -/
def copyPackedFields (sourceNamespace : BVExpr 3) (sourceByteOffset : BVExpr 5)
    (targetWordIndex remainingWordCount : BVExpr 21) (backward : BVExpr 1) : BVExpr 64 :=
  zeroExtend (.append backward (.append remainingWordCount
    (.append targetWordIndex (.append sourceByteOffset sourceNamespace rfl) rfl) rfl) rfl) 13

def copyMemory (space owner index time : PortWord) (value : Array PortWord) : Array PortWord :=
  #[constantWord 1, space, owner, index, time] ++ value

def chooseWords (selector : Nat) (yes no : Array PortWord) : Array PortWord :=
  (yes.zip no).map fun (a,b) => .select selector a b

/-- Add one or subtract one, with the wrap bit. A prefix of equal
bits determines the flipped suffix; each new prefix uses one product. -/
def copyIndexStep {width : Nat} (index : BVExpr width) (backward : BVExpr 1) :
    BVExpr width × BVExpr 1 := Id.run do
  let mut result : BVExpr width := .const 0
  let mut flip : BVExpr 1 := .const 1
  for position in List.range width do
    let value : BVExpr 1 := .extract position 1 index
    let bit := BVExpr.bin value .xor flip
    result := .bin result .xor (.un (.rotateLeft position) (.extract 0 width bit))
    flip := .bin flip .and (.bin value .xor backward)
  return (result,flip)

def copyFull (offset : Fin 32) : Except String NamedCircuit := do
  let first : BVExpr 256 := .var 9
  let second : BVExpr 256 := .var 10
  let copied : BVExpr 256 := if offset.val = 0 then first else
    .extract (256 - 8 * offset.val) 256 (.append first second rfl)
  let direction : BVExpr 1 := .extract 0 1 (scalarInput 8)
  let space : BVExpr 3 := .extract 0 3 (scalarInput 2)
  let source : BVExpr 59 := .extract 0 59 (scalarInput 4)
  let target : BVExpr 21 := .extract 0 21 (scalarInput 6)
  let count : BVExpr 21 := .extract 0 21 (scalarInput 7)
  let sourceStep := copyIndexStep source direction
  let targetStep := copyIndexStep target direction
  let countStep := copyIndexStep count (.const 1)
  let sourceNext := zeroExtend sourceStep.1 5
  let targetNext := zeroExtend targetStep.1 43
  let remaining := zeroExtend countStep.1 43
  let secondIndex := add64 (zeroExtend source 5) (scalarConstant 1)
  let sameOwner := BVExpr.bin (.un .not (anyBit space)) .and
    (.un .not (anyBit (.bin (scalarInput 3) .xor (scalarInput 5))))
  let same := fun index : BVExpr 64 => BVExpr.bin sameOwner .and
    (.un .not (anyBit (.bin index .xor (zeroExtend target 43))))
  let aliasFirst := same (zeroExtend source 5)
  let aliasSecond : BVExpr 1 := if offset.val = 0 then .const 0 else same secondIndex
  let targetActive := BVExpr.un .not (.bin aliasFirst .or aliasSecond)
  let ordinary := wordLimbs copied ++ [
    add64 (scalarInput 1) (scalarConstant 1), sourceNext, targetNext, remaining,
    secondIndex,zeroExtend aliasFirst 63,zeroExtend aliasSecond 63,zeroExtend targetActive 63,
    copyPackedFields space (.const (.ofNat 5 offset.val)) target count direction,
    copyPackedFields space (.const (.ofNat 5 offset.val)) targetStep.1 countStep.1 direction]
  let more := anyBit (.extract 1 20 count)
  let guards := [
    carry (scalarInput 1),zeroExtend countStep.2 63,
    zeroExtend (.un .not (.bin
      (.bin (.un .not (anyBit space)) .or (.un .not (anyBit (.bin space .xor (.const 2)))))
      .or (.un .not (anyBit (.bin space .xor (.const 5)))))) 63,
    zeroExtend (.bin more .and sourceStep.2) 63,
    zeroExtend (.bin more .and targetStep.2) 63,
    timestampGuard (scalarInput 12) (scalarInput 1),
    .bin (timestampGuard (scalarInput 14) (scalarInput 1)) .and (bitMask targetActive)] ++
      if offset.val = 0 then [] else [
        zeroExtend (.extract 59 1 secondIndex) 63,
        timestampGuard (scalarInput 13) (scalarInput 1)]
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
    zeroInputs := (Array.range 63).map (· + 8 * 64 + 1) ++
      (Array.range 61).map (· + 2 * 64 + 3) ++
      (Array.range 5).map (· + 4 * 64 + 59) ++
      (Array.range 43).map (· + 6 * 64 + 21) ++
      (Array.range 43).map (· + 7 * 64 + 21)
    zeroOutputs := (Array.range (64 * guards.length)).map (· + 64 * ordinary.length)
    receives := #[
      copyControl (inputWord 1) (inputWord 4) (outputWord 12),
      copyMemory (inputWord 2) (inputWord 3) (inputWord 4) (inputWord 21) firstWords,
      copyMemory (constantWord 0) (inputWord 5) (inputWord 6) (inputWord 23) previousWords] ++ extraReceive
    sends := #[
      copyControl (outputWord 4) (outputWord 5) (outputWord 13),
      copyMemory (inputWord 2) (inputWord 3) (inputWord 4) (inputWord 1)
        (chooseWords 9 #[outputWord 0,outputWord 1,outputWord 2,outputWord 3] firstWords),
      copyMemory (constantWord 0) (inputWord 5) (inputWord 6)
        (.select 11 (inputWord 1) (inputWord 23))
        (chooseWords 11 #[outputWord 0,outputWord 1,outputWord 2,outputWord 3] previousWords)] ++ extraSend }

/-- One final handler is shared by all alignments and directions. -/
def copyDone : Except String NamedCircuit := do
  let packed := copyPackedFields (.extract 0 3 (scalarInput 2))
    (.extract 0 5 (scalarInput 10)) (.extract 0 21 (scalarInput 6))
    (.extract 0 21 (scalarInput 7)) (.extract 0 1 (scalarInput 8))
  let circuit ← lower (Array.replicate 11 64) packed
  return {
    name := "copy_done"
    circuit
    zeroInputs := (Array.range 64).map (· + 7 * 64)
    receives := #[#[constantWord 3,inputWord 0,inputWord 1,inputWord 3,inputWord 4,
      inputWord 5,outputWord 0,inputWord 9]]
    sends := #[#[constantWord 6,inputWord 0,inputWord 9,inputWord 1]] }

/-- A big-endian window beginning at one of the first word's 32 bytes.
The five conditional fixed shifts run from 128 down to 8 bits. They compose
to a shift by eight times the byte offset. The final upper-half projection
then discards substantially more intermediate mux outputs than low-to-high
stage order, without changing the selected window. -/
def copyWordWindow (first second : BVExpr 256) (offset : BVExpr 5) : BVExpr 256 :=
  let shifted : BVExpr 512 := (List.range 5).reverse.foldl (fun current stage =>
    let shifted := BVExpr.shiftLeft current (.const (.ofNat 8 (8 * 2 ^ stage)))
    .bin current .xor (.bin (.bin current .xor shifted) .and
      (.replicate 512 (.extract stage 1 offset) rfl))) (.append first second rfl)
  .extract 256 256 shifted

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
