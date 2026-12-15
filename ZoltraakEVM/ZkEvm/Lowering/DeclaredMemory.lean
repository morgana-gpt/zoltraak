import ZkEvm.Lowering.Declared
import ZkEvm.Lowering.InlineMemory

/-! Eliminate the sequential maps from the declared protocol. The order
on each disjoint channel is the dense rank of its projected accesses. -/
set_option autoImplicit false
namespace ZkEvm.Lowering.Declared
variable {Key Value Boundary : Type}

/-- Choose any finite cover. Entries outside it must remain unchanged. -/
def cells (initial : KV.Map Key Value) (operations : List (KV.Op Key Value))
    (finalMap : KV.Map Key Value) : Prop :=
  ∃ boundary : InlineMemory.Boundary Key Value,
    boundary.initial = initial ∧ boundary.finalMap = finalMap ∧
    InlineMemory.covered boundary operations ∧
    (InlineMemory.rule boundary).supports (InlineMemory.canonical boundary operations)

theorem cells_eq [DecidableEq Key] :
    @cells Key Value = Run KV.step := by
  funext initial operations finalMap
  apply propext
  constructor
  · rintro ⟨boundary, rfl, rfl, covered, checked⟩
    exact (InlineMemory.canonical_iff boundary operations covered).mp checked
  · intro ran
    have unchanged := ((MemoryBus.sparse ..).mp ran).1
    let boundary : InlineMemory.Boundary Key Value :=
      ⟨MemoryBus.touched operations, MemoryBus.touched_unique operations, initial, finalMap, unchanged⟩
    have covered : InlineMemory.covered boundary operations :=
      fun operation member => (MemoryBus.touched_exact operations _).mpr ⟨_, member, rfl⟩
    exact ⟨boundary, rfl, rfl, covered, (InlineMemory.canonical_iff boundary _ covered).mpr ran⟩

def indexed (operations : List (IR.Stack.Op Value)) : Prop :=
  ∃ finalHeight accesses finalCells,
    History.Emits IR.Stack.emit 0 operations accesses finalHeight ∧
    cells (fun _ => none) accesses finalCells

theorem indexed_eq : @indexed Value = IR.Stack.check := by
  funext operations
  unfold indexed IR.Stack.check
  rw [cells_eq]

def expanded : Check Value := fun initial commands finalMap =>
  ∃ batch, IR.Log.Lower commands batch ∧ cells initial batch.map finalMap ∧
    indexed batch.undo ∧ indexed (batch.cuts ++ [.height 0])

theorem expanded_eq : @expanded Value = snapshots := by
  rw [← journal_eq]
  unfold expanded journal
  rw [cells_eq, indexed_eq, indexed_eq]

def scalar (policy : Policy Boundary Value) (boundary : Boundary)
    (declarations : Declarations Value) (trace : Trace Value) : Prop :=
  policy.valid boundary declarations ∧
  (∀ command ∈ trace.flatten, allowed policy declarations command) ∧
  ∃ initial finalState,
    matchesCells policy.kind declarations Cell.initial initial ∧
    matchesCells policy.kind declarations Cell.finalValue finalState ∧
    cells initial.ram (trace.flatten.filterMap ramAccess) finalState.ram ∧
    cells initial.ordinary (trace.flatten.filterMap (ordinaryAccess policy.kind)) finalState.ordinary ∧
    expanded initial.transactional (trace.flatten.filterMap (scopedAccess policy.kind)) finalState.transactional

theorem scalar_eq (policy : Policy Boundary Value) :
    scalar policy = accepts policy snapshots := by
  unfold scalar accepts
  rw [cells_eq, cells_eq, expanded_eq]

end ZkEvm.Lowering.Declared
