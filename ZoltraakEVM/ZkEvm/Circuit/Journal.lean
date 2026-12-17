import ZkEvm.Circuit.Declarations

/-! Undo visits restore one word-valued KV entry. Writes to the journal
are intended to be inlined into opcode components. There is no KV read
or KV write component in the registry. Popping restores the KV word and
clears all three journal values at the same current clock. Together with
zero initialization and append at the owned logical head, this preserves
zero values at and above that head, including while flag 9 owns rollback. -/
set_option autoImplicit false
namespace ZkEvm.Circuit
open Std.Tactic.BVDecide

/-- Owner is 160 bits. Its top limb shares a word with the undo kind.
An undo entry occupies header, key and value cells at one trail index. -/
def undoHeader (owner : BVExpr 160) (generation : BVExpr 64) (kind : Nat) : BVExpr 256 :=
  .append generation (.append (.const (.ofNat 32 kind)) owner rfl) rfl

def kvPort (kind : PortWord) (owner : Array PortWord) (generation : PortWord)
    (key : Array PortWord) (time : PortWord) (value : Array PortWord) : Array PortWord :=
  #[constantWord 1, kind] ++ owner ++ #[generation] ++ key ++ #[time] ++ value

def revertControl (time trail : PortWord) : Array PortWord :=
  #[constantWord 9,inputWord 0,time,trail,inputWord 3,inputWord 4]

/-- Timestamp checks and trail progress are scalar constraints. Header
and key are consumed on the same memory bus as the restored value. -/
def revertWord : Except String NamedCircuit := do
  let header : BVExpr 256 := .var 5
  let kind : BVExpr 64 := zeroExtend (.extract 160 32 header) 32
  let ownerTop : BVExpr 64 := zeroExtend (.extract 128 32 header) 32
  let generation : BVExpr 64 := .extract 192 64 header
  let isLifecycle := BVExpr.un .not (anyBit (.bin kind .xor (scalarConstant 22)))
  let ordinaryKind := BVExpr.bin
    (.bin (.un .not (scalarLess kind (scalarConstant 11))) .and
      (.un .not (scalarLess (scalarConstant 17) kind))) .and
    (anyBit (.bin kind .xor (scalarConstant 15)))
  let allowedKind := BVExpr.bin ordinaryKind .or isLifecycle
  let index := scalarSubtract (scalarInput 2) (scalarConstant 1)
  let ordinary := [add64 (scalarInput 1) (scalarConstant 1), index, kind, ownerTop, generation]
  let guards := [
    carry (scalarInput 1), borrow (scalarInput 1) (scalarConstant 1),
    borrow (scalarInput 2) (scalarConstant 1), borrow index (scalarInput 3),
    zeroExtend (.un .not allowedKind) 63] ++
    (List.range 4).map (fun i => timestampGuard (scalarInput (9 + i)) (scalarInput 1))
  let ⟨_, expr⟩ := packWords (ordinary ++ guards)
  let circuit ← lower #[64,64,64,64,64,256,256,256,256,64,64,64,64] expr
  let owner := #[inputWord 5,inputWord 6,outputWord 3]
  let key := #[inputWord 9,inputWord 10,inputWord 11,inputWord 12]
  let previous := #[inputWord 13,inputWord 14,inputWord 15,inputWord 16]
  let current := #[inputWord 17,inputWord 18,inputWord 19,inputWord 20]
  let h0 := #[inputWord 5,inputWord 6,inputWord 7,inputWord 8]
  let record := fun space time value => copyMemory (constantWord space) (inputWord 0) (outputWord 1) time value
  return {
    name := "revert_word"
    circuit
    zeroOutputs := (Array.range (64 * guards.length)).map (· + 64 * ordinary.length)
    receives := #[
      revertControl (inputWord 1) (inputWord 2),
      record 8 (inputWord 21) h0,
      record 9 (inputWord 22) key,
      record 10 (inputWord 23) previous,
      kvPort (outputWord 2) owner (outputWord 4) key (inputWord 24) current]
    sends := #[
      revertControl (outputWord 0) (outputWord 1),
      record 8 (inputWord 1) (Array.replicate 4 (constantWord 0)),
      record 9 (inputWord 1) (Array.replicate 4 (constantWord 0)),
      record 10 (inputWord 1) (Array.replicate 4 (constantWord 0)),
      kvPort (outputWord 2) owner (outputWord 4) key (inputWord 1) previous] }

def revertDone : Except String NamedCircuit := do
  let circuit ← lower (Array.replicate 5 64) (.bin (scalarInput 2) .xor (scalarInput 3))
  return {
    name := "revert_done"
    circuit
    zeroOutputs := Array.range 64
    receives := #[revertControl (inputWord 1) (inputWord 2)]
    sends := #[#[constantWord 8,inputWord 0,inputWord 4,inputWord 1,inputWord 2]] }

def resourceComponents : Except String (Array NamedCircuit) := do
  return (← concreteComponents).push (← revertWord) |>.push (← revertDone)

end ZkEvm.Circuit
