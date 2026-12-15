import ZkEvm.EVM.Scalar.Bounds

set_option autoImplicit false
namespace ZkEvm.EVM.Scalar
open Lowering

variable (devices : Devices)

/-- Fuel counts deterministic transitions, independently of visit fusion. -/
def run : Nat → Control → Store → Option (Result × Cursor × Store)
  | _, (.halted result, cursor), store => some (result, cursor, store)
  | 0, _, _ => none
  | fuel + 1, control, store => do
    let (next, updated, _) ← execute devices control store
    run fuel next updated

theorem run_iff (fuel : Nat) (before : Control) (store : Store) (result : Result)
    (cursor : Cursor) (last : Store) :
    run devices fuel before store = some (result, cursor, last) ↔
    ∃ pieces, List.length pieces ≤ fuel ∧
      Run (transition devices) (before, store) pieces (terminal result cursor, last) := by
  induction fuel generalizing before store with
  | zero =>
    rcases before with ⟨phase, state⟩
    cases phase with
    | halted answer =>
      constructor
      · simp [run]
        rintro rfl rfl rfl
        exact .nil _
      · rintro ⟨_ | _, short, chain⟩
        · cases chain; rfl
        · simp at short
    | busy _ | boot _ =>
      constructor
      · simp [run]
      · rintro ⟨_ | _, short, chain⟩
        · cases chain
        · simp at short
  | succ fuel smaller =>
    rcases before with ⟨phase, state⟩
    cases phase with
    | halted answer =>
      constructor
      · simp [run]
        rintro rfl rfl rfl
        exact ⟨[], by simp, .nil _⟩
      · rintro ⟨_, _, chain⟩
        cases chain with
        | nil => rfl
        | cons first _ => simp [transition, execute, script, Script.run] at first
    | busy _ | boot _ =>
      constructor
      · simp only [run]
        intro success
        obtain ⟨⟨next, updated, ops⟩, actual, tailRun⟩ := Option.bind_eq_some_iff.mp success
        obtain ⟨pieces, bound, tail⟩ := (smaller next updated).mp tailRun
        exact ⟨ops :: pieces, Nat.succ_le_succ bound, .cons (t := (next, updated)) actual tail⟩
      · rintro ⟨_, short, chain⟩
        cases chain with
        | cons first tail =>
          unfold transition at first
          dsimp at first
          rw [run, first]
          · exact (smaller ..).mpr ⟨_, Nat.le_of_succ_le_succ short, tail⟩
          · simp

theorem allFit {start finish pieces} (chain : Run (transition devices) start pieces finish) :
    ∀ ops ∈ pieces, List.length ops ≤ 15 := by
  induction chain with
  | nil => simp
  | cons first _ shorter =>
    exact List.forall_mem_cons.mpr ⟨transition_bound ((execute_iff ..).mp first).1, shorter⟩

def accepts (before : Control) (store : Store) (result : Result) (cursor : Cursor)
    (last : Store) : Prop :=
  ∃ boundary : Boundary, boundary.initial = store ∧ boundary.finalMap = last ∧
    (OpenClient.compile (machine devices 15)).accepts
      (OpenClient.inputs boundary (before, terminal result cursor)) []

theorem accepts_iff (before : Control) (store : Store) (result : Result)
    (cursor : Cursor) (last : Store) :
    accepts devices before store result cursor last ↔
      ∃ fuel, run devices fuel before store = some (result, cursor, last) := by
  constructor
  · rintro ⟨boundary, rfl, rfl, accepted⟩
    obtain ⟨pieces, chain, _, _⟩ := (compile_iff ..).mp accepted
    exact ⟨pieces.length, (run_iff ..).mpr ⟨pieces, Nat.le_refl _, chain⟩⟩
  · rintro ⟨fuel, ran⟩
    obtain ⟨pieces, _, chain⟩ := (run_iff ..).mp ran
    have memory : Run KV.step store pieces.flatten last := (separate devices chain).2
    let boundary : Boundary := ⟨MemoryBus.touched pieces.flatten, MemoryBus.touched_unique _,
      store, last, ((MemoryBus.sparse ..).mp memory).1⟩
    have cover : InlineMemory.covered boundary pieces.flatten :=
      fun op member => (MemoryBus.touched_exact ..).mpr ⟨op, member, rfl⟩
    exact ⟨boundary, rfl, rfl, (compile_iff ..).mpr ⟨pieces, chain, cover, allFit devices chain⟩⟩

theorem deterministic {before store first second left right last other}
    (a : accepts devices before store first left last)
    (b : accepts devices before store second right other) :
    first = second ∧ left = right ∧ last = other := by
  obtain ⟨n, ran⟩ := (accepts_iff ..).mp a
  obtain ⟨m, ran'⟩ := (accepts_iff ..).mp b
  have more {fuel cap : Nat} {r c s} (fits : fuel ≤ cap)
      (done : run devices fuel before store = some (r, c, s)) :
      run devices cap before store = some (r, c, s) := by
    obtain ⟨pieces, short, chain⟩ := (run_iff ..).mp done
    exact (run_iff ..).mpr ⟨pieces, Nat.le_trans short fits, chain⟩
  have same := (more (Nat.le_max_left n m) ran).symm.trans (more (Nat.le_max_right n m) ran')
  simpa using same

end ZkEvm.EVM.Scalar
