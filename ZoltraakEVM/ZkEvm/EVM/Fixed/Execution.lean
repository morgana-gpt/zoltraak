import ZkEvm.EVM.Fixed.Evidence

/-! Ordered authenticated declarations and a terminating scalar execution.
Neither a finite store map nor a dictionary is supplied by the verifier. -/
set_option autoImplicit false
namespace ZkEvm.EVM.Fixed
open Scalar Roots Lowering

private theorem pass_sound {stmt : Statement} {ledger rows next tail output evidence}
    (applied : Checked K evidence (pass stmt ledger rows) next)
    (later : Checked K evidence (rest stmt.input.initialRoot stmt.claim.result next tail) output) :
    Checked K evidence (rest stmt.input.initialRoot stmt.claim.result ledger (rows ++ tail)) output := by
  induction rows generalizing ledger with
  | nil =>
    rw [pass] at applied
    rw [applied.pure_eq] at later
    exact later
  | cons row rows shorter =>
    rw [pass] at applied
    obtain ⟨middle, one, more⟩ := Checked.split applied
    exact advance_sound one (shorter more)

private theorem apply_sound {stmt : Statement} {ledger events last evidence}
    (ran : Run (Apply stmt) ledger events last)
    (included : ∀ bytes ∈ images events, bytes ∈ evidence)
    (finalized : Checked K evidence (settle stmt.input.initialRoot stmt.claim.result last)
      stmt.claim.finalRoot) :
    Checked K evidence (rest stmt.input.initialRoot stmt.claim.result ledger (allRows events))
      stmt.claim.finalRoot := by
  induction ran with
  | nil => simpa only [rest, settle, allRows, changes, List.flatMap_nil, List.filter_nil,
      commitFrom] using finalized
  | @cons before action next events last head _ shorter =>
    exact pass_sound (stmt := stmt) (widen (Segment.valid head)
      (fun bytes mem => included bytes (by simp [images, mem])))
      (shorter (fun bytes mem => included bytes (by simp [images, mem])) finalized)

structure Witness where
  events : List Action
  last : Ledger
  cursor : Cursor
  finalSegment : Segment
  steps : List (List Access)

def Witness.rows (witness : Witness) := allRows witness.events

def Witness.evidence (witness : Witness) :=
  images witness.events ++ witness.finalSegment.nodes

structure Execution (pre : Precompiles) (stmt : Statement) (publicData : List Fact)
    (witness : Witness) : Prop where
  reads : Run (Read stmt.input) .idle witness.events .idle
  updates : Run (Apply stmt) ⟨stmt.input.initialRoot, none⟩ witness.events witness.last
  finalRoot : settled stmt witness.last witness.finalSegment
  publicFields : (witness.rows.flatMap packets).Perm publicData
  sorted : Sorted witness.rows
  trace : Trace pre.devices (boundary witness.rows sorted) (Scalar.root stmt.input.message)
    stmt.claim.result witness.cursor witness.steps

variable {pre : Precompiles} {stmt : Statement} {data : List Fact} {witness : Witness}

theorem Execution.opened (run : Execution pre stmt data witness) :
    Openings stmt.input witness.evidence witness.rows := by
  exact openings run.reads run.sorted (fun _ member => List.mem_append_left _ member)

theorem Execution.committed (run : Execution pre stmt data witness) :
    Checked K witness.evidence (commit stmt.input.initialRoot stmt.claim.result witness.rows)
      stmt.claim.finalRoot :=
  apply_sound (stmt := stmt) run.updates
    (fun _ member => List.mem_append_left _ member)
    (widen (Segment.valid run.finalRoot) (fun _ member => List.mem_append_right _ member))

theorem agreement {tx : Input} {a b : Roots.Claim} {left right}
    (one : Execution pre ⟨tx, a⟩ data left) (two : Execution pre ⟨tx, b⟩ data right)
    (clean : ¬Clash K left.evidence right.evidence) :
    a = b ∧ left.steps = right.steps ∧ left.cursor = right.cursor := by
  have same := agree one.sorted two.sorted (one.publicFields.trans two.publicFields.symm)
    one.opened two.opened clean
  have firstRun := one.trace
  have secondRun := two.trace
  have firstCommit := one.committed
  have secondCommit := two.committed
  obtain ⟨steps, result, cursor⟩ := replay _ firstRun secondRun same
  cases a; cases b
  simp only at result firstRun secondRun firstCommit secondCommit
  rw [← steps, ← cursor] at secondRun
  subst_vars
  rw [commit_eq one.sorted two.sorted (frame firstRun secondRun same)] at firstCommit
  exact ⟨by rw [Checked.agree firstCommit secondCommit clean], steps, cursor⟩

end ZkEvm.EVM.Fixed
