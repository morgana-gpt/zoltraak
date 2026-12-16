import ZkEvm.Circuit.NodeHash

/-! Hash suspended big-endian byte slices through the distinguished Keccak-f
component. Full blocks use fixed byte alignment; only the final boundary has
variable positioning. Completion34 retains source namespace/owner, binding
the request identity (run,ticket,namespace,owner). No source copy or
permutation circuit is introduced. -/
set_option autoImplicit false
namespace ZkEvm.Circuit
open Std.Tactic.BVDecide

def keccakSliceByteSwap (value : BVExpr 64) : BVExpr 64 :=
  (List.range 8).foldl (fun result byte => .bin result .xor
    (.un (.rotateLeft (8 * byte)) (zeroExtend (.extract (8 * (7-byte)) 8 value) 56))) (.const 0)

def keccakSliceInputWord (first : Nat) : BVExpr 256 :=
  .append (scalarInput (first+3)) (.append (scalarInput (first+2))
    (.append (scalarInput (first+1)) (scalarInput first) rfl) rfl) rfl

/-- Byte at a fixed position in the six supplied EVM words. -/
def keccakSliceFixedByte (position : Nat) : BVExpr 8 :=
  let bit := 8 * (31 - position % 32)
  .extract (bit % 64) 8 (scalarInput (32 + 4 * (position / 32) + bit / 64))

def keccakSliceFixedLane (position : Nat) : BVExpr 64 :=
  (List.range 8).foldl (fun result byte => .bin result .xor
    (.un (.rotateLeft (8 * byte)) (zeroExtend (keccakSliceFixedByte (position+byte)) 56))) (.const 0)

/-- Payload0–6 is run, ticket, clock, namespace, owner, address, remaining.
The 25 sponge lanes follow, giving a33-word cursor including the flag. -/
def keccakSliceCursor (clock address remaining : PortWord) (lanes : Array PortWord) : Array PortWord :=
  #[constantWord 33,inputWord 0,inputWord 1,clock,inputWord 3,inputWord 4,address,remaining] ++ lanes

def keccakSliceBegin (empty : Bool) : Except String NamedCircuit := do
  let address := scalarInput 5
  let size := scalarInput 6
  let space := scalarInput 3
  let endpoint := rippleAdd (zeroExtend address 1) (zeroExtend size 1)
  let validSpace := BVExpr.bin
    (.bin (.un .not (anyBit space)) .or
      (.un .not (anyBit (.bin space .xor (.const 2))))) .or
    (.un .not (anyBit (.bin space .xor (.const 5))))
  let guards := if empty then [size] else [
    zeroExtend (.un .not (anyBit size)) 63,
    zeroExtend (.extract 64 1 endpoint.1) 63,
    zeroExtend endpoint.2 63,
    zeroExtend (.un .not validSpace) 63,
    borrow (scalarInput 2) (scalarConstant 1)]
  let ⟨_,expression⟩ := packWords guards
  let emptyHash : Nat := 0xc5d2460186f7233c927e7db2dcc703c0e500b653ca82273b7bfad8045d85a470
  return {
    name := if empty then "keccak_slice_begin_empty" else "keccak_slice_begin"
    circuit := ← lower (Array.replicate 7 64) expression
    zeroOutputs := Array.range (64 * guards.length)
    receives := #[#[constantWord 32] ++ laneInputs 0 7]
    sends := if empty then #[#[constantWord 34,inputWord 0,inputWord 1,inputWord 2] ++
      (Array.range 4).map (fun limb => constantWord ((emptyHash / 2^(64*limb)) % 2^64)) ++
        #[inputWord 3,inputWord 4]]
      else #[keccakSliceCursor (inputWord 2) (inputWord 5) (inputWord 6)
        (Array.replicate 25 (constantWord 0))] }

/-- Inputs0–31 are cursor payload;32–55 six source words;56–61 old
source timestamps;62–86 the actual Keccak-f result lanes. -/
def keccakSliceFull (alignment : Fin 32) : Except String NamedCircuit := do
  let count := (alignment.val + 136 + 31) / 32
  let base := BVExpr.shiftRight (scalarInput 5) (.const (5 : BitVec 8))
  let absorbed := (List.range 25).map fun lane => if lane < 17 then
    BVExpr.bin (scalarInput (7+lane)) .xor (keccakSliceFixedLane (alignment.val+8*lane))
    else scalarInput (7+lane)
  let ordinary := absorbed ++ [add64 (scalarInput 2) (scalarConstant 1),
    add64 (scalarInput 5) (scalarConstant 136),scalarSubtract (scalarInput 6) (scalarConstant 136)] ++
    (List.range count).map (fun index => add64 base (scalarConstant index))
  let guards := [carry (scalarInput 2),borrow (scalarInput 6) (scalarConstant 136),
    .bin (.bin (scalarInput 5) .and (.const 31)) .xor (.const (.ofNat 64 alignment.val))] ++
    (List.range count).map (fun index => timestampGuard (scalarInput (56+index)) (scalarInput 2))
  let ⟨_,expression⟩ := packWords (ordinary ++ guards)
  let mut receives := #[keccakSliceCursor (inputWord 2) (inputWord 5) (inputWord 6) (laneInputs 7 25)]
  let mut sends := #[keccakSliceCursor (outputWord 25) (outputWord 26) (outputWord 27) (laneInputs 62 25)]
  for index in [:count] do
    let record := fun time => copyMemory (inputWord 3) (inputWord 4)
      (outputWord (28+index)) time (laneInputs (32+4*index) 4)
    receives := receives.push (record (inputWord (56+index)))
    sends := sends.push (record (inputWord 2))
  return {
    name := s!"keccak_slice_full_{alignment.val}"
    circuit := ← lower (Array.replicate 87 64) expression
    receives
    sends
    calls := #[⟨"keccak_f",laneOutputs 0 25,laneInputs 62 25⟩]
    zeroOutputs := (Array.range (64 * guards.length)).map (· + 64 * ordinary.length) }

inductive KeccakSliceFinal where
  | empty | aligned | unaligned
  deriving DecidableEq

/-- The same six source slots as full visits;62–65 are the four native
final digest lanes. Those lanes become an EVM word by byte/limb reversal. -/
def keccakSliceFinal (kind : KeccakSliceFinal) (laneAlignment : Fin 4 := 0) : Except String NamedCircuit := do
  let empty := kind == .empty
  let unaligned := kind == .unaligned
  let fixedAlignment := 8 * laneAlignment.val
  let count := if empty then 0 else if unaligned then 6 else 5
  let offset : BVExpr 5 := if unaligned then .extract 0 5 (scalarInput 5)
    else .const (.ofNat 5 fixedAlignment)
  let base := BVExpr.shiftRight (scalarInput 5) (.const (5 : BitVec 8))
  let span : BVExpr 9 := .bin (zeroExtend offset 4) .add
    (zeroExtend (.extract 0 8 (scalarInput 6)) 1)
  let sourceWord := fun index => keccakSliceInputWord (32+4*index)
  let window := fun index => if unaligned then
    copyWordWindow (sourceWord index) (sourceWord (index+1)) offset else sourceWord index
  let data := (List.range 17).map fun lane => if empty then (.const 0 : BVExpr 64)
    else if unaligned then keccakSliceByteSwap (.extract (192 - 64*(lane%4)) 64 (window (lane/4)))
    else keccakSliceFixedLane (fixedAlignment+8*lane)
  let active := (List.range count).map fun index =>
    zeroExtend (unsignedLess (.const (.ofNat 9 (32*index))) span) 63
  let ordinary := data ++ [add64 (scalarInput 2) (scalarConstant 1)] ++
    (List.range count).map (fun index => add64 base (scalarConstant index)) ++ active ++
    (List.range 4).map (fun limb => keccakSliceByteSwap (scalarInput (65-limb)))
  let guards := [carry (scalarInput 2),
    if empty then scalarInput 6 else borrow (scalarInput 6) (scalarConstant 1),
    borrow (scalarConstant 135) (scalarInput 6)] ++
    (if empty then [] else if unaligned then [zeroExtend (.un .not (anyBit (.extract 0 3 (scalarInput 5)))) 63]
      else [zeroExtend (.bin (.extract 0 5 (scalarInput 5)) .xor (.const (.ofNat 5 fixedAlignment))) 59]) ++
    (List.range count).map (fun index => gated (.extract 0 1 (active.getD index (.const 0)))
      (timestampGuard (scalarInput (56+index)) (scalarInput 2)))
  let ⟨_,expression⟩ := packWords (ordinary ++ guards)
  let mut receives := #[keccakSliceCursor (inputWord 2) (inputWord 5) (inputWord 6) (laneInputs 7 25)]
  let mut sends := #[#[constantWord 34,inputWord 0,inputWord 1,outputWord 17] ++
    laneOutputs (18+2*count) 4 ++ #[inputWord 3,inputWord 4]]
  for index in [:count] do
    let record := fun time => copyMemory (inputWord 3) (inputWord 4)
      (outputWord (18+index)) time (laneInputs (32+4*index) 4)
    receives := receives.push (record (inputWord (56+index)))
    sends := sends.push (record (.select (18+count+index) (inputWord 2) (inputWord (56+index))))
  return {
    name := s!"keccak_slice_final_{if empty then "empty" else if unaligned then "unaligned" else if fixedAlignment = 0 then "aligned" else s!"aligned_{fixedAlignment}"}"
    circuit := ← lower (Array.replicate 66 64) expression
    receives
    sends
    calls := #[⟨"keccak_final",laneInputs 7 25 ++ laneOutputs 0 17 ++ #[inputWord 6],laneInputs 62 4⟩]
    zeroOutputs := (Array.range (64 * guards.length)).map (· + 64 * ordinary.length) }

def keccakSliceWorkers : Except String (Array NamedCircuit) := do
  let mut workers := #[← keccakSliceBegin true,← keccakSliceBegin false]
  for alignment in List.finRange 32 do workers := workers.push (← keccakSliceFull alignment)
  return workers ++ #[← keccakSliceFinal .empty,← keccakSliceFinal .aligned,
    ← keccakSliceFinal .aligned 1,← keccakSliceFinal .aligned 2,← keccakSliceFinal .aligned 3,
    ← keccakSliceFinal .unaligned]

end ZkEvm.Circuit
