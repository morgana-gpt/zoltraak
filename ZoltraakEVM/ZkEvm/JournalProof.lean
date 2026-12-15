import ZkEvm.Journal

/-! The journal implements nested snapshots for every key and value type.
    All reads in the expansion must come from an actual KV execution. -/
set_option autoImplicit false
namespace ZkEvm.Journal
open KV

variable {K V : Type} [DecidableEq K]

private theorem empty {m t : Map K V} : Run KV.step m [] t ↔ t = m := by
  constructor
  · intro h; cases h; rfl
  · rintro rfl; exact .nil _

private theorem read {m t : Map K V} {k v ops} :
    Run KV.step m (.read k v :: ops) t ↔ m k = v ∧ Run KV.step m ops t := by
  constructor
  · intro h
    cases h with
    | cons first tail =>
      simp [KV.step] at first
      exact ⟨first.1, first.2 ▸ tail⟩
  · rintro ⟨eq, tail⟩
    exact Run.cons ⟨eq, rfl⟩ tail

private theorem write {m t : Map K V} {k v ops} :
    Run KV.step m (.write k v :: ops) t ↔ Run KV.step (put m k v) ops t := by
  constructor
  · intro h
    cases h with
    | cons first tail =>
      simp [KV.step] at first
      rwa [first] at tail
  · exact fun tail => Run.cons rfl tail

private theorem exchange {m t : Map K V} {k old v ops} :
    Run KV.step m (.exchange k old v :: ops) t ↔ m k = old ∧ Run KV.step (put m k v) ops t := by
  constructor
  · intro h
    cases h with
    | cons first tail =>
      obtain ⟨valid, rfl⟩ := first
      exact ⟨valid, tail⟩
  · rintro ⟨eq, tail⟩
    exact Run.cons ⟨eq, rfl⟩ tail

private theorem replay {m t : Map K V} {log : List (K × V)} :
    Run KV.step m (log.map fun (k, old) => Op.write k old) t ↔ t = rewind m log := by
  induction log generalizing m with
  | nil => exact empty
  | cons entry log ih =>
    rcases entry with ⟨k, old⟩
    simpa only [List.map_cons, write, rewind, List.foldl_cons] using ih (m := put m k old)

/-- Appending one undo record preserves every saved snapshot, including a cut
    at the former end of the log. -/
private theorem keepAfterWrite (m : Map K V) (k : K) (v : V) (log : List (K × V))
    (cut : Nat) (le : cut ≤ log.length) :
    rewind (put m k v) (((k, m k) :: log).take (((k, m k) :: log).length - cut)) =
      rewind m (log.take (log.length - cut)) := by
  simp only [List.length_cons, Nat.succ_sub le, List.take_succ_cons, rewind, List.foldl_cons, KV.undo]

/-- After rolling back to 'mark', the rest of the journal still recovers
    any enclosing checkpoint. This also permits equal adjacent cuts. -/
private theorem keepAfterRestore (m : Map K V) (log : List (K × V)) (mark cut : Nat)
    (bound : mark ≤ log.length) (outer : cut ≤ mark) :
    let n := log.length - mark
    rewind (rewind m (log.take n)) ((log.drop n).take ((log.drop n).length - cut)) =
      rewind m (log.take (log.length - cut)) := by
  dsimp
  rw [rewind, rewind, ← List.foldl_append, ← List.take_add, List.length_drop]
  rw [show log.length - mark + (log.length - (log.length - mark) - cut) =
    log.length - cut by omega]
  rfl

private abbrev High (K V : Type) := Scope.State (Map K V)
private abbrev Low (K V : Type) := Map K V × Book K V

private def agree (s : High K V) (t : Low K V) (cmd : Scope.Cmd (Op K V)) : Prop :=
  (∀ t', step KV.step t cmd t' → ∃ s', Scope.step KV.step s cmd s' ∧ rep s' t') ∧
  (∀ s', Scope.step KV.step s cmd s' → ∃ t', step KV.step t cmd t' ∧ rep s' t')

private theorem coincide {s s' : High K V} {t t' : Low K V} {cmd : Scope.Cmd (Op K V)}
    (same : rep s' t')
    (high : ∀ u, Scope.step KV.step s cmd u ↔ u = s')
    (low : ∀ u, step KV.step t cmd u ↔ u = t') :
    agree s t cmd := by
  constructor
  · intro u h; rw [(low u).mp h]; exact ⟨s', (high _).mpr rfl, same⟩
  · intro u h; rw [(high u).mp h]; exact ⟨t', (low _).mpr rfl, same⟩

private theorem saveStep {s : High K V} {t : Low K V} (h : rep s t) :
    agree s t .save := by
  apply coincide (s' := ⟨s.now, s.now :: s.saved⟩)
    (t' := (t.1, ⟨t.2.undo, t.2.undo.length :: t.2.cuts⟩))
  · obtain ⟨now, sorted, root, saved⟩ := h
    refine ⟨now, ?_, ?_, ?_⟩
    · have bound := (List.pairwise_cons.mp sorted).1
      exact List.pairwise_cons.mpr ⟨by simpa using bound, sorted⟩
    · cases d : t.2.cuts <;> simp [d] at root ⊢ <;> exact root
    · simp [now, saved, rewind]
  · intro u; simp [Scope.step]
  · rintro ⟨m, b⟩
    simp [step, expand, empty, and_assoc]
    exact and_comm.trans (and_congr_right fun _ => eq_comm)

private theorem readStep {s : High K V} {t : Low K V} (h : rep s t) (k : K) (v : V) :
    agree s t (.act (.read k v)) := by
  have low (u : Low K V) :
      step KV.step t (.act (.read k v)) u ↔ t.1 k = v ∧ u = t := by
    rcases u with ⟨m, b⟩
    simp [step, expand, read, empty, and_assoc, Prod.ext_iff]
    exact and_comm.trans (by simp [and_assoc, eq_comm])
  have high (u : High K V) :
      Scope.step KV.step s (.act (.read k v)) u ↔ t.1 k = v ∧ u = s := by
    rw [← h.1]
    cases s; cases u; simp [Scope.step, KV.step, and_assoc]
  constructor
  · intro u
    rw [low]
    rintro ⟨ok, rfl⟩
    exact ⟨s, (high _).mpr ⟨ok, rfl⟩, h⟩
  · intro u
    rw [high]
    rintro ⟨ok, rfl⟩
    exact ⟨t, (low _).mpr ⟨ok, rfl⟩, h⟩

private theorem writeStep {s : High K V} {t : Low K V} (h : rep s t) (k : K) (v : V) :
    agree s t (.act (.write k v)) := by
  rcases s with ⟨m, saved⟩
  rcases t with ⟨a, ⟨log, cuts⟩⟩
  obtain ⟨rfl, sorted, root, views⟩ := h
  cases cuts with
  | nil =>
    apply coincide (s' := ⟨put m k v, saved⟩) (t' := (put m k v, ⟨log, []⟩))
    · exact ⟨rfl, sorted, root, by simpa using views⟩
    · rintro ⟨_, _⟩; simp [Scope.step, KV.step]
    · rintro ⟨_, _⟩; simp [step, expand, write, empty, and_assoc]
      exact and_comm.trans (and_congr_right fun _ => eq_comm)
  | cons mark rest =>
    apply coincide (s' := ⟨put m k v, saved⟩) (t' := (put m k v, ⟨(k, m k) :: log, mark :: rest⟩))
    · refine ⟨rfl, ?_, root, ?_⟩
      · obtain ⟨bounds, ord⟩ := List.pairwise_cons.mp sorted
        exact List.pairwise_cons.mpr ⟨fun cut hc => Nat.le_succ_of_le (bounds cut hc), ord⟩
      · rw [show saved = _ from views]
        apply List.map_congr_left
        intro cut hc
        exact (keepAfterWrite m k v log cut ((List.pairwise_cons.mp sorted).1 cut hc)).symm
    · rintro ⟨_, _⟩; simp [Scope.step, KV.step]
    · rintro ⟨_, _⟩
      simp [step, expand, Option.exists, exchange, empty, and_assoc]
      constructor
      · rintro ⟨old, rfl, rfl, rfl⟩
        exact ⟨rfl, rfl⟩
      · rintro ⟨rfl, rfl⟩
        exact ⟨m k, rfl, rfl, rfl⟩

private theorem exchangeStep {s : High K V} {t : Low K V} (h : rep s t) (k : K) (old v : V) :
    agree s t (.act (.exchange k old v)) := by
  have low (u : Low K V) : step KV.step t (.act (.exchange k old v)) u ↔
      t.1 k = old ∧ step KV.step t (.act (.write k v)) u := by
    by_cases cut : t.2.cuts.isEmpty
    · simp [step, expand, cut, write, exchange, empty, and_assoc, and_left_comm, and_comm]
    · simp [step, expand, cut, Option.exists, exchange, empty, and_assoc, and_comm]
      constructor
      · rintro ⟨book, rfl, updated⟩
        exact ⟨rfl, _, book, rfl, updated⟩
      · rintro ⟨rfl, _, book, rfl, updated⟩
        exact ⟨book, rfl, updated⟩
  have high (u : High K V) : Scope.step KV.step s (.act (.exchange k old v)) u ↔
      t.1 k = old ∧ Scope.step KV.step s (.act (.write k v)) u := by
    simp [Scope.step, KV.step, h.1, and_assoc]
  constructor
  · intro next valid
    obtain ⟨equal, written⟩ := (low _).mp valid
    obtain ⟨after, ok, same⟩ := (writeStep h k v).1 next written
    exact ⟨after, (high _).mpr ⟨equal, ok⟩, same⟩
  · intro next valid
    obtain ⟨equal, written⟩ := (high _).mp valid
    obtain ⟨after, ok, same⟩ := (writeStep h k v).2 next written
    exact ⟨after, (low _).mpr ⟨equal, ok⟩, same⟩

private theorem releaseStep {s : High K V} {t : Low K V} (h : rep s t) :
    agree s t .release := by
  rcases s with ⟨m, saved⟩
  rcases t with ⟨a, ⟨log, cuts⟩⟩
  obtain ⟨rfl, sorted, root, views⟩ := h
  dsimp at sorted views
  subst saved
  cases cuts with
  | nil => simp [agree, Scope.step, step, expand]
  | cons mark rest =>
    apply coincide (s' := ⟨m, rest.map fun cut => rewind m (log.take (log.length - cut))⟩)
      (t' := (m, ⟨if rest.isEmpty then [] else log, rest⟩))
    · have ord : (log.length :: rest).Pairwise (· ≥ ·) := by
        obtain ⟨bounds, o⟩ := List.pairwise_cons.mp sorted
        exact List.pairwise_cons.mpr ⟨fun cut hc => bounds cut (by simp [hc]), o.of_cons⟩
      cases rest with
      | nil => simp [rep]
      | cons cut cs =>
        refine ⟨rfl, ord, ?_, rfl⟩
        simpa using root
    · intro u; simp [Scope.step]
    · rintro ⟨_, _⟩
      simp [step, expand, empty, and_assoc]
      exact and_comm.trans (and_congr_right fun _ => eq_comm)

private theorem restoreStep {s : High K V} {t : Low K V} (h : rep s t) :
    agree s t .restore := by
  rcases s with ⟨m, saved⟩
  rcases t with ⟨a, ⟨log, cuts⟩⟩
  obtain ⟨rfl, sorted, root, views⟩ := h
  dsimp at sorted views
  subst saved
  cases cuts with
  | nil => simp [agree, Scope.step, step, expand]
  | cons mark rest =>
    let n := log.length - mark
    have bound : mark ≤ log.length := (List.pairwise_cons.mp sorted).1 mark (by simp)
    have remain : (log.drop n).length = mark := by
      rw [List.length_drop]; unfold n; omega
    apply coincide (s' := ⟨rewind m (log.take n),
        rest.map fun cut => rewind m (log.take (log.length - cut))⟩)
      (t' := (rewind m (log.take n), ⟨log.drop n, rest⟩))
    · refine ⟨rfl, ?_, ?_, ?_⟩
      · change ((log.drop n).length :: rest).Pairwise (· ≥ ·)
        rw [remain]
        exact sorted.of_cons
      · cases rest with
        | nil =>
          have zero : mark = 0 := by simpa using root
          simp [n, zero]
        | cons cut cs => simpa using root
      · apply List.map_congr_left
        intro cut member
        have outer : cut ≤ mark := (List.pairwise_cons.mp sorted.of_cons).1 cut member
        exact (keepAfterRestore m log mark cut bound outer).symm
    · intro u; simp [Scope.step, n]
    · rintro ⟨_, _⟩
      simp [step, expand, Nat.not_lt_of_ge bound, -List.map_take, replay, and_assoc, n]
      exact and_comm.trans (and_congr_right fun _ => eq_comm)

private theorem agreeStep {s : High K V} {t : Low K V} (h : rep s t) :
    ∀ cmd, agree s t cmd
  | .act (.read k v) => readStep h k v
  | .act (.write k v) => writeStep h k v
  | .act (.exchange k old v) => exchangeStep h k old v
  | .save => saveStep h
  | .release => releaseStep h
  | .restore => restoreStep h

/-- Journal expansion and snapshot semantics agree for all requests and
    adversarial hints, without assuming decidable equality of values. -/
theorem correct (K V : Type) [DecidableEq K] : Correct K V where
  sound h op := (agreeStep h _).1 _ op
  complete h op := (agreeStep h _).2 _ op

variable [DecidableEq V]

private def perform (m : Map K V) (op : Op K V) : Option (Map K V) :=
  match op with
  | .write k v => some (put m k v)
  | .exchange k old v => if m k = old then some (put m k v) else none
  | .read k v => if m k = v then some m else none

private theorem execute (m t : Map K V) (ops : List (Op K V)) :
    ops.foldlM perform m = some t ↔ Run KV.step m ops t := by
  induction ops generalizing m with
  | nil => simp [empty, eq_comm]
  | cons a ops ih =>
    cases a with
    | read k v =>
      by_cases valid : m k = v <;> simp [List.foldlM_cons, perform, read, valid, ih]
    | exchange k old v =>
      by_cases valid : m k = old <;> simp [List.foldlM_cons, perform, exchange, valid, ih]
    | write k v => simp [List.foldlM_cons, perform, write, ih]

private def oldValue (m : Map K V) (e : Scope.Cmd (Op K V)) : Option V :=
  match e with
  | .act (.write k _) => some (m k)
  | _ => none

omit [DecidableEq V] in
/-- The only expansion that consults advice emits an exchange checking the old value. -/
private theorem hintEq {m t : Map K V} {b b' : Book K V} {cmd hint ops}
    (code : expand b cmd hint = some (ops, b')) (run : Run KV.step m ops t) :
    expand b cmd (oldValue m cmd) = some (ops, b') := by
  cases cmd with
  | save | release | restore => exact code
  | act op =>
    cases op with
    | read | exchange => exact code
    | write k v =>
      by_cases noCut : b.cuts.isEmpty
      · simpa [expand, noCut] using code
      cases hint with
      | none => simp [expand, noCut] at code
      | some old =>
        have h := code
        simp [expand, noCut] at h
        rw [← h.1] at run
        rw [show oldValue m (.act (.write k v)) = some old from congrArg some (exchange.mp run).1]
        exact code

/-- The executable procedure admits exactly the transitions of the relational journal. -/
theorem honest_iff (s t : Map K V × Book K V) (e : Scope.Cmd (Op K V)) :
    honest s e = some t ↔ step KV.step s e t := by
  rcases s with ⟨m, b⟩
  rcases t with ⟨u, c⟩
  change ((expand b e (oldValue m e)).bind fun (ops, d) =>
    (ops.foldlM perform m).bind fun result => some (result, d)) = some (u, c) ↔ _
  simp only [Option.bind_eq_some_iff, Prod.exists, Option.some.injEq, Prod.mk.injEq,
    execute, step]
  constructor
  · rintro ⟨ops, _, code, _, run, rfl, rfl⟩
    exact ⟨oldValue m e, ops, code, run⟩
  · rintro ⟨_, ops, code, run⟩
    exact ⟨ops, c, hintEq code run, u, run, rfl, rfl⟩

theorem honest_run_iff (s t : Map K V × Book K V) (es : List (Scope.Cmd (Op K V))) :
    es.foldlM honest s = some t ↔ Run (step KV.step) s es t := by
  induction es generalizing s with
  | nil =>
    constructor
    · intro h
      change some s = some t at h
      obtain rfl := Option.some.inj h
      exact .nil _
    · intro h; cases h; rfl
  | cons e es ih =>
    rw [List.foldlM_cons]
    change ((honest s e).bind fun u => es.foldlM honest u) = some t ↔ _
    simp only [Option.bind_eq_some_iff, honest_iff, ih]
    constructor
    · rintro ⟨_, first, tail⟩
      exact .cons first tail
    · intro h
      cases h with
      | cons first tail => exact ⟨_, first, tail⟩

end ZkEvm.Journal
