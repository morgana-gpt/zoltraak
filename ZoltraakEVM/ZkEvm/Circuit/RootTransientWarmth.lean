import ZkEvm.Circuit.RootAdmission

/-! Declaration endpoints for one admitted transaction generation. One
ordered cursor per namespace includes every authoritative public warm
member and every additional observed cold key. No opcode data access is
implemented here: accesses retain their existing inline KV/undo ports. -/
set_option autoImplicit false
namespace ZkEvm.Circuit
open Std.Tactic.BVDecide

/-- Canonical numeric160-bit owner, low scalar limb first. -/
def rootAuxiliaryOwner (first : Nat) : BVExpr 160 :=
  .append (.extract 0 32 (scalarInput (first+2)))
    (.append (scalarInput (first+1)) (scalarInput first) rfl) rfl

def rootAuxiliaryWord (first : Nat) : BVExpr 256 :=
  .append (scalarInput (first+3)) (.append (scalarInput (first+2))
    (.append (scalarInput (first+1)) (scalarInput first) rfl) rfl) rfl

/-- Cursor102 has literal namespace, fixed admitted run/generation, seen
bit and the previous key. Namespace14 has literal zero slot limbs. -/
def rootAuxiliaryCursor (space : Nat) (seen : PortWord)
    (owner slot : Array PortWord) : Array PortWord :=
  #[constantWord 102,constantWord space,inputWord 0,inputWord 1,seen] ++ owner ++ slot

/-- Physical0..9=[run,g,seen,previousOwner3,previousSlot4] for12/13;
namespace14 uses only0..5 and literal previousSlot0. The sole public
header owns this declaration stream, including unused public warm keys. -/
def rootAuxiliaryAnchor (space : Nat) : Except String NamedCircuit := do
  let ordinary := [zeroExtend (.extract 0 1 (scalarInput 2)) 63,
    zeroExtend (.extract 0 32 (scalarInput 5)) 32]
  let ⟨_,expression⟩ := packWords ordinary
  let zero := Array.replicate 4 (constantWord 0)
  let previousOwner := #[inputWord 3,inputWord 4,outputWord 1]
  let previousSlot := if space == 14 then zero else laneInputs 6 4
  return {
    name := if space == 12 then "root_transient_anchor" else if space == 13 then
      "root_slot_warmth_anchor" else "root_account_warmth_anchor"
    circuit := ← lower (Array.replicate (if space == 14 then 6 else 10) 64) expression
    receives := #[#[constantWord 101,constantWord 0,constantWord space,inputWord 0,inputWord 1],
      rootAuxiliaryCursor space (outputWord 0) previousOwner previousSlot]
    sends := #[rootAuxiliaryCursor space (constantWord 0)
      (Array.replicate 3 (constantWord 0)) zero] }

/-- Namespace12/13 rows use cursor payload0..9, owner10..12,slot13..16,
finalTS17. Transient appends actual finalWord18..21; cold13 appends its
canonical final bit18; public13 has no final-value hint. Namespace14 rows
use cursor payload0..5,owner6..8,finalTS9; cold14 appends finalBit10.
The initial cursor has literal zero previous-key fields; exact cursor
matching enforces them on the first row, without a per-key-width mask.
Strict comparison uses416 or160bits, never key+1. -/
def rootAuxiliaryDeclare (space : Nat) (publicWarm : Bool := false) : Except String NamedCircuit := do
  let account := space == 14
  let transient := space == 12
  let ownerFirst := if account then 6 else 10
  let timeIndex := if account then 9 else 17
  let seen : BVExpr 1 := .extract 0 1 (scalarInput 2)
  let previousOwner := rootAuxiliaryOwner 3
  let nextOwner := rootAuxiliaryOwner ownerFirst
  let ordered := if account then unsignedLess previousOwner nextOwner else
    unsignedLess (.append previousOwner (rootAuxiliaryWord 6) rfl : BVExpr 416)
      (.append nextOwner (rootAuxiliaryWord 13) rfl : BVExpr 416)
  let ordinary := [zeroExtend seen 63,
    zeroExtend (.extract 128 32 previousOwner) 32,
    zeroExtend (.extract 128 32 nextOwner) 32] ++
    (if !transient && !publicWarm then
      [zeroExtend (.extract 0 1 (scalarInput (timeIndex+1))) 63] else [])
  let guards := [gated seen (zeroExtend (.un .not ordered) 63)]
  let ⟨_,expression⟩ := packWords (ordinary ++ guards)
  let zero := Array.replicate 4 (constantWord 0)
  let previousOwnerPort := #[inputWord 3,inputWord 4,outputWord 1]
  let previousSlot := if account then zero else laneInputs 6 4
  let owner := #[inputWord ownerFirst,inputWord (ownerFirst+1),outputWord 2]
  let slot := if account then zero else laneInputs 13 4
  let initialValue := #[constantWord (if publicWarm then 1 else 0),
    constantWord 0,constantWord 0,constantWord 0]
  let finalValue := if transient then laneInputs 18 4 else
    #[if publicWarm then constantWord 1 else outputWord 3,
      constantWord 0,constantWord 0,constantWord 0]
  let record := fun stamp value => kvPort (constantWord space) owner (inputWord 1) slot stamp value
  let receives := #[rootAuxiliaryCursor space (outputWord 0) previousOwnerPort previousSlot,
    record (inputWord timeIndex) finalValue] ++
    (if publicWarm then #[#[constantWord 101,constantWord 1,constantWord space,
      inputWord 0,inputWord 1] ++ owner ++ (if account then #[] else slot)] else #[])
  return {
    name := if transient then "root_transient_declare" else if account then
      if publicWarm then "root_account_warmth_public" else "root_account_warmth_cold"
      else if publicWarm then "root_slot_warmth_public" else "root_slot_warmth_cold"
    circuit := ← lower (Array.replicate
      (if transient then 22 else timeIndex+1+(if publicWarm then 0 else 1)) 64) expression
    receives
    sends := #[rootAuxiliaryCursor space (constantWord 1) owner slot,record (constantWord 0) initialValue]
    zeroOutputs := (Array.range (64*guards.length)).map (· + 64*ordinary.length) }

def rootTransientWarmthWorkers : Except String (Array NamedCircuit) := do
  return #[← rootAuxiliaryAnchor 12,← rootAuxiliaryAnchor 13,← rootAuxiliaryAnchor 14,
    ← rootAuxiliaryDeclare 12,← rootAuxiliaryDeclare 13,← rootAuxiliaryDeclare 13 true,
    ← rootAuxiliaryDeclare 14,← rootAuxiliaryDeclare 14 true]

end ZkEvm.Circuit
