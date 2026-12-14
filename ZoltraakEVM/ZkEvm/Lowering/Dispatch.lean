import ZkEvm.Lowering.Ownership
import ZkEvm.Lowering.Choice

/-! Two-byte calls. The preceding component supplies the payload and guesses
the high byte. Only an installed conformation at that address can consume it. -/
set_option autoImplicit false
namespace ZkEvm.Lowering.Dispatch

abbrev Byte := Fin 256
abbrev Address := Fin 65536

def pack (opcode conformation : Byte) : Address :=
  ⟨opcode.val + 256 * conformation.val, by omega⟩

theorem bytes (opcode conformation : Byte) :
    (pack opcode conformation).val % 256 = opcode.val ∧
    (pack opcode conformation).val / 256 = conformation.val := by
  simp only [pack]
  omega

structure Jump (Payload : Type) where
  payload : Payload
  guess : Byte

variable {Payload Input Output Candidate Flag Private : Type} {count : Nat}

structure DispatchTable (Payload : Type) (count : Nat) where
  fetch : Payload → Byte
  opcode : Fin count → Byte
  conformation : Fin count → Byte
  unique : Function.Injective fun tag => pack (opcode tag) (conformation tag)

namespace DispatchTable
variable (dispatch : DispatchTable Payload count)

def destination (jump : Jump Payload) : Address :=
  pack (dispatch.fetch jump.payload) jump.guess

/-- Even a guess for which no conformation exists must remain private. -/
def layout (extra : Nat) : Layout count (65536 + extra) where
  address tag := Fin.castAdd extra (pack (dispatch.opcode tag) (dispatch.conformation tag))
  unique := by
    intro first second equal
    exact dispatch.unique (Fin.ext (congrArg (@Fin.val (65536 + extra)) equal))
  reserved id := (∃ jump, Fin.castAdd extra (dispatch.destination jump) = id) ∨
    ∃ tag, Fin.castAdd extra (pack (dispatch.opcode tag) (dispatch.conformation tag)) = id
  owns tag := .inr ⟨tag, rfl⟩

variable (family : Family Payload Output Candidate count)

/-- A visit consumes a jump addressed to its own tag. The fetched byte
comes from the original payload, so guessing cannot change the opcode. -/
def targets : Family (Jump Payload) Output (Fin count × Candidate) count where
  input candidate := ⟨family.input candidate.2, dispatch.conformation candidate.1⟩
  outputs candidate := family.outputs candidate.2
  width := family.width
  check tag candidate := tag = candidate.1 ∧
    dispatch.fetch (family.input candidate.2) = dispatch.opcode tag ∧ family.check tag candidate.2

def owner (Flag : Type) (extra : Nat) : Ownership (dispatch.targets family).table Flag (65536 + extra) where
  layout := dispatch.layout extra
  flags _ := False
  channel := Empty.elim
  covers := by intro message; contradiction
  addressed := by intro visit checked message; contradiction

variable {caller : Network Input (Jump Payload) Private}

def connect (extra : Nat) (sender : Ownership caller Flag (65536 + extra))
    (separate : sender.layout.Separate (dispatch.layout extra)) :
    sender.Connection (dispatch.owner family Flag extra) where
  separate := separate
  distinct := by simp [owner]
  wire jump := .call (Fin.castAdd extra (dispatch.destination jump))
  fresh _ := False
  unused := by simp
  covers jump := .inl ⟨jump, rfl⟩
  addressed := by
    rintro ⟨tag, candidateTag, candidate⟩ ⟨same, fetched, _⟩ jump member destination equal
    change tag = candidateTag at same
    subst candidateTag
    change dispatch.fetch (family.input candidate) = dispatch.opcode tag at fetched
    simp only [List.mem_singleton] at member
    subst jump
    cases equal
    simp [owner, layout, DispatchTable.destination, targets, fetched]

theorem dispatch_iff
    (opcodeCorrect : ∀ tag candidate, family.enabled tag candidate →
      dispatch.fetch (family.input candidate) = dispatch.opcode tag)
    (payload : Payload) (outputs : List Output) :
    (∃ guess, (dispatch.targets family).table.accepts [⟨payload, guess⟩] outputs) ↔
      family.table.accepts [payload] outputs := by
  simp only [Family.single]
  constructor
  · rintro ⟨guess, tag, ⟨candidateTag, candidate⟩, ⟨⟨_, _, checked⟩, width⟩, input, order⟩
    exact ⟨tag, candidate, ⟨checked, width⟩, congrArg Jump.payload input, order⟩
  · rintro ⟨tag, candidate, valid, rfl, order⟩
    exact ⟨dispatch.conformation tag, tag, (tag, candidate),
      ⟨⟨rfl, opcodeCorrect tag candidate valid, valid.1⟩, valid.2⟩, rfl, order⟩

end DispatchTable
end ZkEvm.Lowering.Dispatch
