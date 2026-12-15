import ZkEvm.Store

/-! One lowering of scoped KV to ordinary KV and two LIFO stacks.
    The expansion relation is independent of the ordinary KV implementation. -/
set_option autoImplicit false
namespace ZkEvm.Journal
open KV
variable {K V R : Type}

structure Book (K V : Type) where
  undo : List (K × V) := []       -- newest first
  cuts : List Nat := []            -- saved log lengths, innermost first
  deriving Repr, DecidableEq

/-- A guessed old value is authenticated by the first ordinary KV request.
    Only a rollback may issue the internal writes produced by 'restore'. -/
def expand (b : Book K V) (cmd : Scope.Cmd (Op K V)) (hint : Option V) :
    Option (List (Op K V) × Book K V) :=
  match cmd with
  | .act (.read k v) => some ([.read k v], b)
  | .act (.write k v) =>
    if b.cuts.isEmpty then some ([.write k v], b)
    else do
      let old ← hint
      return ([.exchange k old v], { b with undo := (k, old) :: b.undo })
  | .act (.exchange k old v) =>
    some ([.exchange k old v], if b.cuts.isEmpty then b else {b with undo := (k, old) :: b.undo})
  | .save => some ([], { b with cuts := b.undo.length :: b.cuts })
  | .release => do
    let _ :: rest := b.cuts | none
    return ([], ⟨if rest.isEmpty then [] else b.undo, rest⟩)
  | .restore => do
    let mark :: rest := b.cuts | none
    if mark > b.undo.length then none else
      let n := b.undo.length - mark
      let writes := (b.undo.take n).map fun (k, old) => Op.write k old
      return (writes, ⟨b.undo.drop n, rest⟩)

/-- The hidden primitive trace and its endpoints must agree with the expansion.
    This also works when 'base' itself checks a nondeterministic implementation. -/
def step (base : Step R (Op K V)) : Step (R × Book K V) (Scope.Cmd (Op K V)) :=
  fun s e t => ∃ hint ops, expand s.2 e hint = some (ops, t.2) ∧ Run base s.1 ops t.1

variable [DecidableEq K]

def rewind (m : Map K V) (log : List (K × V)) : Map K V :=
  log.foldl (fun a kv => put a kv.1 kv.2) m

/-- Each ghost checkpoint must be recoverable, including those below the top.
    A nonempty cut stack ends at zero because the outermost save begins empty. -/
def rep (high : Scope.State (Map K V)) (low : Map K V × Book K V) : Prop :=
  let b := low.2
  high.now = low.1 ∧
  (b.undo.length :: b.cuts).Pairwise (· ≥ ·) ∧
  (if b.cuts.isEmpty then b.undo = [] else b.cuts.getLast? = some 0) ∧
  high.saved = b.cuts.map fun cut => rewind low.1 (b.undo.take (b.undo.length - cut))

theorem initial (m : Map K V) : rep ⟨m, []⟩ (m, {}) := by simp [rep]

/-- Journal refinement contract, proved in JournalProof. -/
def Correct (K V : Type) [DecidableEq K] : Prop :=
  Simulation (Scope.step (@KV.step K V _)) (step KV.step) rep

/-- A change in primitive KV need not reopen the proof of 'Correct'. -/
theorem liftBase {base : Step R (Op K V)} {rel : Map K V → R → Prop}
    (sim : Simulation KV.step base rel) :
    Simulation (step KV.step) (step base) (fun a b => rel a.1 b.1 ∧ a.2 = b.2) := by
  constructor
  · rintro s t e t' ⟨h, same⟩ ⟨hint, ops, code, run⟩
    obtain ⟨m, jumps, last⟩ := sim.decode h run
    exact ⟨(m, t'.2), ⟨hint, ops, same.symm ▸ code, jumps⟩, last, rfl⟩
  · rintro s t e s' ⟨h, same⟩ ⟨hint, ops, code, run⟩
    obtain ⟨m, jumps, last⟩ := sim.encode h run
    exact ⟨(m, s'.2), ⟨hint, ops, same ▸ code, jumps⟩, last, rfl⟩

/-- Honest expansion for witness generation, with no oracle for old values. -/
def honest [DecidableEq V] (s : Map K V × Book K V) (e : Scope.Cmd (Op K V)) :
    Option (Map K V × Book K V) := do
  let hint := match e with
    | .act (.write k _) => some (s.1 k)
    | _ => none
  let (ops, b) ← expand s.2 e hint
  let m ← ops.foldlM (fun m op => match op with
    | .write k v => some (put m k v)
    | .exchange k old v => if m k = old then some (put m k v) else none
    | .read k v => if m k = v then some m else none) s.1
  return (m, b)
end ZkEvm.Journal
