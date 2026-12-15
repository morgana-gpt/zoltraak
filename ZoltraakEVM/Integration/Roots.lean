import Integration.Scalar
import ZkEvm.EVM.Roots.Completeness

/-! An authenticated transaction binds the scalar program’s declaration
packets. Only the transaction and its claim are public. -/
set_option autoImplicit false
namespace ZkEvm.EVM.Roots
open Lowering Scalar

def Accepts (devices : Devices) (tx : Transaction) (claim : Claim) (witness : Witness) : Prop :=
  Links devices.crypto.keccak tx claim witness ∧
  RCSModel.AbstractPermCS.Accepts (Scalar.program devices)
    (Network.statement (OpenClient.inputs witness.boundary
      (witness.setup.entry, Scalar.terminal claim.result witness.cursor)) [])

def Proves (devices : Devices) (tx : Transaction) (claim : Claim) : Prop :=
  ∃ witness, Accepts devices tx claim witness

theorem accepts_iff (devices : Devices) (tx : Transaction) (claim : Claim) (witness : Witness) :
    Accepts devices tx claim witness ↔ Links devices.crypto.keccak tx claim witness ∧
      ∃ steps, Execution devices claim witness steps := by
  rw [Accepts, fixed_boundary_iff]
  rfl

/-- Using the cached authenticator discharges the storage side entirely. -/
theorem Authenticated.proves {devices : Devices} {tx evidence boundary result cursor}
    (checked : Authenticated devices.crypto.keccak tx evidence boundary result cursor)
    (accepted : RCSModel.AbstractPermCS.Accepts (Scalar.program devices)
      (Network.statement (OpenClient.inputs boundary
        (checked.setup.entry, Scalar.terminal result cursor)) [])) :
    Proves devices tx ⟨result, checked.finalRoot⟩ :=
  ⟨⟨evidence, checked.setup, boundary, cursor⟩, checked.valid, accepted⟩

theorem conflict {devices tx first second left right}
    (one : Accepts devices tx first left) (two : Accepts devices tx second right)
    (different : first ≠ second) : Clash devices.crypto.keccak left.evidence right.evidence := by
  obtain ⟨a, _, path⟩ := (accepts_iff ..).mp one
  obtain ⟨b, _, other⟩ := (accepts_iff ..).mp two
  exact Classical.byContradiction fun clean => different (agreement a b path other clean).1

/-- No common private catalogue, hash injectivity, deterministic witness
generator or trusted initial scalar map is assumed. -/
theorem determinism_or_keccak_collision {devices tx first second}
    (one : Proves devices tx first) (two : Proves devices tx second) :
    first = second ∨ ∃ left right, Accepts devices tx first left ∧ Accepts devices tx second right ∧
      Collision devices.crypto.keccak (left.evidence ++ right.evidence) := by
  by_cases same : first = second
  · exact .inl same
  obtain ⟨left, a⟩ := one
  obtain ⟨right, b⟩ := two
  exact .inr ⟨left, right, a, b, (conflict a b same).collision⟩

end ZkEvm.EVM.Roots
