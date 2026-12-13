import ZkEvm.History

/-! Typed Stacklets for application data, suspended callers and private logs.
The top is the list head. Reset drops a whole stack without reading stale cells.
A height limit, when needed, belongs to the caller's local constraints. -/
set_option autoImplicit false
namespace ZkEvm.IR.Stack
variable {Value : Type}

inductive Op (Value : Type) where
  | replace (taken put : List Value)
  | peek (depth : Nat) (value : Value)
  | height (expectedHeight : Nat)
  | reset

def step : Step (List Value) (Op Value)
  | stack, .replace removed inserted, finalStack => ∃ rest, stack = removed ++ rest ∧ finalStack = inserted ++ rest
  | stack, .peek depth value, finalStack => stack[depth]? = some value ∧ finalStack = stack
  | stack, .height expectedHeight, finalStack => stack.length = expectedHeight ∧ finalStack = stack
  | _, .reset, finalStack => finalStack = []

abbrev Cells (Value : Type) := KV.Map Nat (Option Value)
abbrev Access (Value : Type) := KV.Op Nat (Option Value)

/-- Read the consumed prefix from top to bottom. -/
def pops (height : Nat) : List Value → List (Access Value)
  | [] => []
  | value :: remaining => .read (height - 1) (some value) :: pops (height - 1) remaining

/-- Install the replacement from bottom to top. -/
def pushes (base : Nat) : List Value → List (Access Value)
  | [] => []
  | value :: remaining => pushes base remaining ++ [.write (base + remaining.length) value]

def emit : History.Emit Nat (Op Value) (Access Value)
  | height, .replace removed inserted, accesses, nextHeight =>
    removed.length ≤ height ∧ nextHeight = height - removed.length + inserted.length ∧
    accesses = pops height removed ++ pushes (height - removed.length) inserted
  | height, .peek depth value, accesses, nextHeight =>
    depth < height ∧ nextHeight = height ∧ accesses = [.read (height - (depth+1)) (some value)]
  | _, .reset, accesses, nextHeight => nextHeight = 0 ∧ accesses = []
  | height, .height expectedHeight, accesses, nextHeight => height = expectedHeight ∧ nextHeight = height ∧ accesses = []

def indexed : Step (Nat × Cells Value) (Op Value) :=
  fun before operation after => ∃ accesses, emit before.1 operation accesses after.1 ∧ Run KV.step before.2 accesses after.2

def Stored : (List Value) → Cells Value → Prop
  | [], _ => True
  | value :: below, cells => cells below.length = some value ∧ Stored below cells

def rep (stack : (List Value)) (representation : Nat × Cells Value) : Prop :=
  representation.1 = stack.length ∧ Stored stack representation.2

variable {cells finalCells : Cells Value} {stack : (List Value)}

private theorem Stored.write (stored : Stored stack cells) (value : Value) (address : Nat) (aboveStack : stack.length ≤ address) :
    Stored stack (KV.put cells address (some value)) := by
  induction stack with
  | nil => trivial
  | cons top below inductionHypothesis =>
    simp only [List.length_cons] at aboveStack
    rw [Stored] at stored ⊢
    rw [KV.other _ _ _ _ (by omega)]
    exact ⟨stored.1, inductionHypothesis stored.2 (by omega)⟩

private theorem Stored.drop (removed : List Value) (stored : Stored (removed ++ stack) cells) : Stored stack cells := by
  induction removed with
  | nil => exact stored
  | cons value removed inductionHypothesis => rw [List.cons_append, Stored] at stored; exact inductionHypothesis stored.2

private theorem Stored.peek (stored : Stored stack cells) (depth : Nat) (value : Value) :
    stack[depth]? = some value ↔ depth < stack.length ∧ cells (stack.length - (depth+1)) = some value := by
  induction stack generalizing depth with
  | nil => simp
  | cons top below inductionHypothesis =>
    rw [Stored] at stored
    cases depth <;> simp [stored.1, inductionHypothesis stored.2]

private theorem noOps : Run KV.step cells [] finalCells ↔ cells = finalCells := by
  constructor
  · intro run; cases run; rfl
  · rintro rfl; exact .nil _

private theorem headOp {operation : Access Value} {accesses : List (Access Value)} :
    Run KV.step cells (operation :: accesses) finalCells ↔
      ∃ middleCells, KV.step cells operation middleCells ∧ Run KV.step middleCells accesses finalCells := by
  constructor
  · intro run; cases run with | cons stepProof tailRun => exact ⟨_, stepProof, tailRun⟩
  · rintro ⟨_, stepProof, tailRun⟩; exact .cons stepProof tailRun

private theorem reads (stored : Stored stack cells) (removed : List Value) :
    removed.length ≤ stack.length ∧ Run KV.step cells (pops stack.length removed) finalCells ↔
      ∃ rest, stack = removed ++ rest ∧ cells = finalCells := by
  induction removed generalizing stack with
  | nil => simp [pops, noOps]
  | cons value removed inductionHypothesis =>
    cases stack with
    | nil => simp
    | cons top below =>
      rw [Stored] at stored
      simp only [List.length_cons, Nat.succ_le_succ_iff, pops, Nat.add_sub_cancel,
        headOp, KV.step, stored.1, List.cons_append, List.cons.injEq]
      simp [and_assoc, exists_and_left] at inductionHypothesis ⊢
      exact ⟨fun ⟨bound, eq, run⟩ => ⟨eq, (inductionHypothesis stored.2).mp ⟨bound, run⟩⟩,
        fun ⟨eq, rest⟩ => let readProof := (inductionHypothesis stored.2).mpr rest; ⟨readProof.1, eq, readProof.2⟩⟩

private theorem writes (stored : Stored stack cells) (inserted : List Value) :
    ∃ updatedCells, (∀ otherCells, Run KV.step cells (pushes stack.length inserted) otherCells ↔ updatedCells = otherCells) ∧
      Stored (inserted ++ stack) updatedCells := by
  induction inserted with
  | nil => exact ⟨cells, fun _ => noOps, stored⟩
  | cons value inserted inductionHypothesis =>
    obtain ⟨updatedCells, run, store⟩ := inductionHypothesis
    refine ⟨KV.put updatedCells (stack.length + inserted.length) value, ?_, ?_⟩
    · intro otherCells
      constructor
      · intro writeRun
        obtain ⟨mid, head, tail⟩ := Run.splitAt (pushes stack.length inserted)
          [.write (stack.length + inserted.length) value] writeRun
        obtain rfl := (run mid).mp head
        simpa [headOp, KV.step, noOps] using tail
      · rintro rfl
        exact ((run updatedCells).mpr rfl).append (.cons (by rfl) (.nil _))
    · rw [List.cons_append, Stored]
      simp only [List.length_append, Nat.add_comm inserted.length, KV.same]
      exact ⟨trivial, store.write _ _ (by simp [Nat.add_comm])⟩

theorem simulation : Simulation (step (Value := Value)) indexed rep := by
  constructor
  · rintro stack ⟨height, cells⟩ operation ⟨nextHeight, finalCells⟩ ⟨rfl : height = stack.length, store⟩ ⟨accesses, emitted, run⟩
    change Stored stack cells at store
    change Run KV.step cells accesses finalCells at run
    cases operation with
    | replace removed inserted =>
      obtain ⟨bound, height, rfl⟩ := emitted
      obtain ⟨afterReads, read, write⟩ := Run.splitAt (pops stack.length removed)
        (pushes (stack.length - removed.length) inserted) run
      obtain ⟨rest, rfl, rfl⟩ := (reads store removed).mp ⟨bound, read⟩
      obtain ⟨updatedCells, unique, kept⟩ := writes (store.drop removed) inserted
      simp only [List.length_append, Nat.add_sub_cancel_left] at write
      obtain rfl := (unique finalCells).mp write
      have eq : nextHeight = (inserted ++ rest).length := by simpa [Nat.add_comm] using height
      exact ⟨_, ⟨rest, rfl, rfl⟩, eq, kept⟩
    | peek depth value =>
      obtain ⟨bound, rfl, rfl⟩ := emitted
      obtain ⟨eq, rfl⟩ : cells (stack.length - (depth+1)) = some value ∧ cells = finalCells := by
        simpa [headOp, noOps, KV.step, and_assoc] using run
      exact ⟨stack, by simp [step, (store.peek depth value).mpr ⟨bound, eq⟩], rfl, store⟩
    | height expectedHeight =>
      obtain ⟨eq, rfl, rfl⟩ := emitted
      obtain rfl := noOps.mp run
      exact ⟨stack, by simp [step]; exact eq, rfl, store⟩
    | reset =>
      obtain ⟨rfl, rfl⟩ := emitted
      exact ⟨[], rfl, rfl, trivial⟩
  · rintro stack ⟨height, cells⟩ operation finalStack ⟨rfl : height = stack.length, store⟩ pass
    change Stored stack cells at store
    cases operation with
    | replace removed inserted =>
      obtain ⟨rest, rfl, rfl⟩ := pass
      obtain ⟨finalCells, run, kept⟩ := writes (store.drop removed) inserted
      obtain ⟨len, read⟩ := (reads (finalCells := cells) store removed).mpr ⟨rest, rfl, rfl⟩
      refine ⟨((inserted ++ rest).length, finalCells), ⟨_, ?_, read.append ((run finalCells).mpr rfl)⟩, rfl, kept⟩
      exact ⟨len, by simp [Nat.add_comm], by simp⟩
    | peek depth value =>
      simp [step, store.peek] at pass
      obtain ⟨⟨bound, eq⟩, rfl⟩ := pass
      exact ⟨(finalStack.length, cells), ⟨_, ⟨bound, rfl, rfl⟩, .cons ⟨eq, rfl⟩ (.nil _)⟩, rfl, store⟩
    | height expectedHeight =>
      simp [step] at pass
      obtain ⟨eq, rfl⟩ := pass
      exact ⟨(finalStack.length, cells), ⟨[], ⟨eq, rfl, rfl⟩, .nil _⟩, rfl, store⟩

    | reset =>
      change finalStack = [] at pass
      subst finalStack
      exact ⟨(0, cells), ⟨[], ⟨rfl, rfl⟩, .nil _⟩, rfl, trivial⟩

/-- No final height or word is observed when this frame is discarded. -/
def check (operations : List (Op Value)) : Prop :=
  ∃ finalHeight accesses finalCells, History.Emits emit 0 operations accesses finalHeight ∧ Run KV.step (fun _ => none) accesses finalCells

theorem correct (operations : List (Op Value)) :
    (∃ finalStack, Run step ([] : List Value) operations finalStack) ↔ check operations := by
  have init : rep ([] : List Value) (0, fun _ => none) := ⟨rfl, trivial⟩
  have flatten := History.collect indexed KV.step emit id
    (fun _ _ eq => eq) (fun height memory => ⟨(height, memory), rfl⟩) (fun _ _ _ => Iff.rfl)
    (0, fun _ => none) operations
  constructor
  · rintro ⟨finalStack, run⟩
    obtain ⟨⟨finalHeight, cells⟩, path, _⟩ := simulation.encode init run
    obtain ⟨accesses, emitted, mem⟩ := (flatten _).mp path
    exact ⟨finalHeight, accesses, cells, emitted, mem⟩
  · rintro ⟨finalHeight, accesses, cells, emitted, mem⟩
    obtain ⟨finalStack, run, _⟩ := simulation.decode init ((flatten (finalHeight, cells)).mpr
      ⟨accesses, emitted, mem⟩)
    exact ⟨finalStack, run⟩

end ZkEvm.IR.Stack
