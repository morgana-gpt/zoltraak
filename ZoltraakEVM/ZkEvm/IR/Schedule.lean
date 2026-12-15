import ZkEvm.IR.Rollback

/-! Bounded rollback visits. The accounting uses the actual Stacklet
replay, so an empty log cannot finance an arbitrary number of pops. -/
set_option autoImplicit false
namespace ZkEvm.IR.Rollback
open Log
variable {Key Value : Type}

theorem bounded : VisitBound Key Value := by
  intro visit
  cases visit <;> simp [emit, Batch.cost, Stack.price] <;>
    intros <;> simp_all [Stack.price]

private theorem heights {visits : List (Visit Key Value)} {before after}
    (run : Run Stack.step before (batch visits).undo after) :
    (visits.map countUndo).sum + after.length ≤ (visits.map countLogged).sum + before.length := by
  induction visits generalizing before with
  | nil => cases run; exact Nat.le_refl _
  | cons visit tail smaller =>
    obtain ⟨middle, first, rest⟩ := Run.splitAt (emit visit).undo (batch tail).undo run
    have later := smaller rest
    have localBound : countUndo visit + middle.length ≤ countLogged visit + before.length := by
      cases visit <;> simp [emit, head, empty, Stack.step] at first <;>
        simp [countUndo, countLogged] <;> grind
    simp only [List.map_cons, List.sum_cons]
    omega

private theorem usage {commands : List (Log.Cmd Key Value)} {visits marker}
    (scheduled : Schedule marker commands visits) :
    visits.length = commands.length + (commands.map countRestore).sum +
      (visits.map countUndo).sum + (if marker.isSome then 1 else 0) ∧
    (batch visits).cost + 2 * (visits.map countLogged).sum ≤
      (commands.map price).sum + 2 * (visits.map countUndo).sum := by
  induction scheduled <;>
    simp [batch, Batch.cost, emit, countUndo, countLogged, countRestore, price, Stack.price] at * <;>
    omega

theorem accounting : Accounting Key Value := by
  intro commands visits before after schedule replay
  have bound := heights (visits := visits) replay.1
  obtain ⟨count, cost⟩ := usage schedule
  exact ⟨bound, by simpa using count, by omega⟩

private def pops {A : Type} : Stack.Op A → List (Stack.Op A)
  | .replace records [] => records.map fun item => .replace [item] []
  | operation => [operation]

private def splitUndo (issued : Batch Key Value) : Batch Key Value :=
  {issued with undo := issued.undo.flatMap pops}

private theorem pop_iff {A : Type} (records : List A) (later : List (Stack.Op A)) (start finish) :
    Run Stack.step start (pops (.replace records []) ++ later) finish ↔
      Run Stack.step start (.replace records [] :: later) finish := by
  induction records generalizing start with
  | nil => simp [pops, head, Stack.step]
  | cons item tail smaller =>
    change Run Stack.step start (.replace [item] [] :: (pops (.replace tail []) ++ later)) finish ↔ _
    simp only [head, smaller, Stack.step, List.nil_append, List.cons_append]
    simp
    constructor
    · rintro ⟨_, rfl, _, rfl, later⟩
      exact ⟨_, rfl, later⟩
    · rintro ⟨_, rfl, later⟩
      exact ⟨_, rfl, _, rfl, later⟩

private theorem split_iff {A : Type} (ops : List (Stack.Op A)) (start finish) :
    Run Stack.step start (ops.flatMap pops) finish ↔ Run Stack.step start ops finish := by
  induction ops generalizing start with
  | nil => rfl
  | cons op rest shorter =>
    rw [List.flatMap_cons]
    cases op with
    | replace removed inserted =>
      cases inserted with
      | nil => rw [pop_iff]; simp only [head, shorter]
      | cons => simp only [pops, List.singleton_append, head, shorter]
    | _ => simp only [pops, List.singleton_append, head, shorter]

private theorem unwind {marker commands visits} (records : List (Key × Value))
    (later : Schedule none commands visits) :
    Schedule (some marker) commands
      ((records.map fun pair => .undo pair.1 pair.2) ++ .finishRestore marker :: visits) := by
  induction records with
  | nil => exact .finishRestore later
  | cons _ _ smaller => exact .undo smaller

private theorem expand {commands : List (Log.Cmd Key Value)} {issued}
    (lower : Lower commands issued) :
    ∃ visits, Schedule none commands visits ∧ batch visits = splitUndo issued := by
  induction lower with
  | nil => exact ⟨[], .done, rfl⟩
  | @cons command commands first rest issue _ shorter =>
    obtain ⟨visits, schedule, same⟩ := shorter
    have merge (visit : Visit Key Value) : batch (visit :: visits) =
        ⟨(emit visit).map ++ (splitUndo rest).map, (emit visit).undo ++ (splitUndo rest).undo,
          (emit visit).cuts ++ (splitUndo rest).cuts⟩ := by rw [← same]; rfl
    cases issue with
    | read => exact ⟨_, .read schedule, (merge _).trans rfl⟩
    | bare => exact ⟨_, .bare schedule, (merge _).trans rfl⟩
    | write => exact ⟨_, .write schedule, (merge _).trans rfl⟩
    | bareExchange => exact ⟨_, .bareExchange schedule, (merge _).trans rfl⟩
    | exchange => exact ⟨_, .exchange schedule, (merge _).trans rfl⟩
    | save => exact ⟨_, .save schedule, (merge _).trans rfl⟩
    | release mark depth =>
      cases depth with
      | zero => exact ⟨_, .releaseLast schedule, (merge _).trans rfl⟩
      | succ => exact ⟨_, .releaseNested schedule, (merge _).trans rfl⟩
    | restore mark records =>
      refine ⟨_, .beginRestore (unwind (marker := mark) records schedule), ?_⟩
      simp [batch, splitUndo] at same
      obtain ⟨mapEq, undoEq, cutsEq⟩ := same
      simp only [batch, List.flatMap_cons, List.flatMap_append, List.flatMap_map, mapEq, undoEq, cutsEq]
      simp [splitUndo, emit, pops]
      induction records <;> simp_all only [List.flatMap_nil, List.map_nil, List.flatMap_cons,
        List.map_cons, List.singleton_append, inverse, and_self]




private def pending (marker : Option Nat) (commands : List (Log.Cmd Key Value))
    (issued : Batch Key Value) : Prop :=
  match marker with
  | none => ∃ rest, Lower commands rest ∧ issued = splitUndo rest
  | some mark => ∃ records : List (Key × Value), ∃ rest, Lower commands rest ∧
      issued = ⟨records.map inverse ++ rest.map,
        (records.map fun item => Stack.Op.replace [item] []) ++
          .height mark :: (splitUndo rest).undo, rest.cuts⟩

private theorem collapse {commands : List (Log.Cmd Key Value)} {visits marker}
    (schedule : Schedule marker commands visits) : pending marker commands (batch visits) := by
  have merge (visit : Visit Key Value) (tail) : batch (visit :: tail) =
      ⟨(emit visit).map ++ (batch tail).map, (emit visit).undo ++ (batch tail).undo,
        (emit visit).cuts ++ (batch tail).cuts⟩ := rfl
  induction schedule with
  | done => exact ⟨{}, .nil, rfl⟩
  | @beginRestore mark _ _ _ smaller =>
    obtain ⟨records, _, tail, equal⟩ := smaller
    rw [merge, equal]
    refine ⟨_, .cons (.restore mark records) tail, ?_⟩
    simp [splitUndo, emit, pops]
  | @undo mark key old _ _ _ smaller =>
    obtain ⟨records, _, tail, equal⟩ := smaller
    rw [merge, equal]
    exact ⟨(key, old) :: records, _, tail, rfl⟩
  | finishRestore _ smaller =>
    obtain ⟨_, tail, equal⟩ := smaller
    rw [merge, equal]
    exact ⟨[], _, tail, rfl⟩
  | read _ smaller | bare _ smaller | write _ smaller | exchange _ smaller
  | bareExchange _ smaller | save _ smaller | releaseLast _ smaller | releaseNested _ smaller =>
    obtain ⟨_, tail, equal⟩ := smaller
    rw [merge, equal]
    first
    | exact ⟨_, .cons (.read ..) tail, rfl⟩
    | exact ⟨_, .cons (.bare ..) tail, rfl⟩
    | exact ⟨_, .cons (.write ..) tail, rfl⟩
    | exact ⟨_, .cons (.exchange ..) tail, rfl⟩
    | exact ⟨_, .cons (.bareExchange ..) tail, rfl⟩
    | exact ⟨_, .cons (.save ..) tail, rfl⟩
    | exact ⟨_, .cons (.release _ 0) tail, rfl⟩
    | exact ⟨_, .cons (.release _ (_ + 1)) tail, rfl⟩

theorem correct : LoweringCorrect := by
  intro TokenType code
  induction code with
  | kv | ram | stack => rfl
  | both _ _ left right => exact and_congr left right
  | choose _ _ shorter => exact exists_congr fun advice => and_congr Iff.rfl (shorter advice)
  | txn _ initial commands last =>
    rw [holds, Log.correct, lower32]
    simp only [holds]
    constructor
    · rintro ⟨issued, low, mapRun, ⟨undo, undoRun⟩, cuts⟩
      obtain ⟨visits, scheduled, equal⟩ := expand low
      refine ⟨visits, scheduled, ?_⟩
      rw [equal]
      exact ⟨mapRun, ⟨undo, (split_iff ..).mpr undoRun⟩, cuts⟩
    · rintro ⟨visits, scheduled, checked⟩
      obtain ⟨issued, low, equal⟩ := collapse scheduled
      rw [equal] at checked
      obtain ⟨mapRun, ⟨undo, undoRun⟩, cuts⟩ := checked
      exact ⟨issued, low, mapRun, ⟨undo, (split_iff ..).mp undoRun⟩, cuts⟩

end ZkEvm.IR.Rollback
