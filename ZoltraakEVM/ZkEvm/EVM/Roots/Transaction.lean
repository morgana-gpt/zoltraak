import ZkEvm.EVM.Roots.Commit

/-! The public transaction and claim mention roots. Declaration endpoints,
the final machine cursor and the preimage dictionary are private. -/
set_option autoImplicit false
namespace ZkEvm.EVM.Roots
open Scalar

structure Claim where
  result : Result
  finalRoot : Word

structure Witness where
  evidence : List Bytes
  setup : Boot
  boundary : Boundary
  cursor : Cursor

structure Links (hash : Hash) (tx : Transaction) (claim : Claim) (witness : Witness) : Prop where
  entry : Checked hash witness.evidence (boot hash tx) witness.setup
  cells : ∀ key ∈ witness.boundary.keys,
    Checked hash witness.evidence (openCell hash tx witness.setup key) (witness.boundary.initial key)
  exit : Checked hash witness.evidence (commit hash tx witness.setup claim.result witness.boundary)
    claim.finalRoot

theorem Checked.pure_eq {A : Type} {a b : A} {hash evidence}
    (valid : Checked hash evidence (pure a) b) : b = a := by
  obtain ⟨_, localRun, _⟩ := valid
  cases localRun
  rfl

theorem Links.rollback {hash tx claim witness}
    (valid : Links hash tx claim witness) (failed : claim.result.status ≠ .success) :
    claim.finalRoot = tx.initialRoot := by
  have ran := valid.exit
  rw [unsuccessful _ _ _ _ _ failed] at ran
  exact ran.pure_eq

def Execution (devices : Devices) (claim : Claim) (witness : Witness)
    (steps : List (List Access)) : Prop :=
  Trace devices witness.boundary witness.setup.entry claim.result witness.cursor steps

/-- Equality also holds for the trace, including all accesses in reverted
frames. Neither the private key sets nor the preimage lists need coincide. -/
theorem agreement {devices : Devices} {tx first second left right steps other}
    (a : Links devices.crypto.keccak tx first left)
    (b : Links devices.crypto.keccak tx second right)
    (one : Execution devices first left steps) (two : Execution devices second right other)
    (clean : ¬Clash devices.crypto.keccak left.evidence right.evidence) :
    first = second ∧ steps = other ∧ left.cursor = right.cursor ∧
      SameChanges left.boundary right.boundary := by
  rcases first with ⟨result, root⟩
  rcases second with ⟨answer, finalRoot⟩
  rcases left with ⟨prior, setup, boundary, cursor⟩
  rcases right with ⟨later, start, witness, state⟩
  obtain ⟨bootOne, initial, final⟩ := a
  obtain ⟨bootTwo, initial', final'⟩ := b
  simp only [Execution] at *
  have entry := Checked.agree bootOne bootTwo clean
  subst start
  have equal : ∀ key ∈ boundary.keys, key ∈ witness.keys →
      boundary.initial key = witness.initial key :=
    fun key mem mem' => Checked.agree (initial key mem) (initial' key mem') clean
  obtain ⟨rfl, rfl, rfl⟩ := replay devices one two equal
  have changes := frame one two equal
  rw [commit_eq changes] at final
  have roots := Checked.agree final final' clean
  subst finalRoot
  exact ⟨rfl, rfl, rfl, changes⟩

end ZkEvm.EVM.Roots
