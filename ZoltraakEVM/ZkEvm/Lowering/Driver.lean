import ZkEvm.Lowering.Reference

/-! A loop of deterministic components. Each visit checks one complete
script and emits its ordered transcript as a single packet. Only the boundary receives a claim and supplies store endpoints. -/
set_option autoImplicit false
namespace ZkEvm.Lowering

structure Driver (Hot Result Query : Type) (Reply : Query → Type) where
  count : Nat
  tag : Hot → Fin count
  body : Hot → Script.Code Reply (Hot ⊕ Result)

namespace Driver
variable {Hot Result Query Store : Type} {Reply : Query → Type}
  (driver : Driver Hot Result Query Reply)

abbrev Batch (Query : Type) (Reply : Query → Type) := List (Sigma Reply)
abbrev Ticket (Hot Result : Type) := Nat × (Hot ⊕ Result)
structure Row where
  index : Nat
  hot : Hot
  next : Hot ⊕ Result
  batch : Batch Query Reply
  valid : Script.Local (driver.body hot) next batch

def source (row : driver.Row) : Ticket Hot Result := (row.index, .inl row.hot)

def target (row : driver.Row) : Ticket Hot Result := (row.index + 1, row.next)

def packet (row : driver.Row) : Bus.Packet (Batch Query Reply) (Store × Store) :=
  (.inl row.batch, row.index)

inductive Local : Hot ⊕ Result → List (Batch Query Reply) → Result → Prop where
  | finish (result : Result) : Local (.inr result) [] result
  | step {hot next batch rest result} :
      Script.Local (driver.body hot) next batch →
      Local next rest result →
      Local (.inl hot) (batch :: rest) result

def Balance (start finish : Ticket Hot Result) (rows : List (driver.Row)) : Prop :=
  (start :: rows.map driver.target).Perm (finish :: rows.map driver.source)

private theorem noCycles {rows : List (driver.Row)}
    (balance : (rows.map driver.target).Perm (rows.map driver.source)) :
    rows = [] := by
  have absent : ∀ bound : Nat, ∀ row ∈ rows, row.index < bound → False := by
    intro bound
    induction bound with
    | zero => intros; omega
    | succ bound smaller =>
      intro row present below
      obtain ⟨prior, member, equal⟩ := List.mem_map.mp
        (balance.mem_iff.mpr (List.mem_map.mpr ⟨row, present, rfl⟩))
      have index := congrArg Prod.fst equal
      change prior.index + 1 = row.index at index
      exact smaller prior member (by omega)
  cases rows with
  | nil => rfl
  | cons row rest => exact (absent (row.index + 1) row (by simp) (by omega)).elim

private def numbered (history : List (Batch Query Reply)) (start : Nat) :
    List (Bus.Packet (Batch Query Reply) (Store × Store)) :=
  (history.map Sum.inl).zipIdx start

private theorem follow (rows : List (driver.Row)) (start : Ticket Hot Result)
    (last : Nat) (result : Result) (balance : driver.Balance start (last, .inr result) rows) :
    ∃ history, driver.Local start.2 history result ∧ last = start.1 + history.length ∧
      (rows.map (driver.packet (Store := Store))).Perm (numbered history start.1) := by
  suffices aux : ∀ fuel : Nat, ∀ (rows : List (driver.Row)) (start : Ticket Hot Result),
      rows.length < fuel → driver.Balance start (last, .inr result) rows →
      ∃ history, driver.Local start.2 history result ∧ last = start.1 + history.length ∧
        (rows.map (driver.packet (Store := Store))).Perm (numbered history start.1) from
    aux _ rows start (Nat.lt_succ_self _) balance
  intro fuel
  induction fuel with
  | zero => intros; omega
  | succ fuel smaller =>
    intro rows start short balanced
    rcases List.mem_cons.mp (balanced.mem_iff.mp List.mem_cons_self) with equal | member
    · subst start
      have empty := driver.noCycles balanced.cons_inv
      subst rows
      exact ⟨[], .finish result, rfl, .refl _⟩
    obtain ⟨row, present, rfl⟩ := List.mem_map.mp member
    obtain ⟨before, after, rfl⟩ := List.mem_iff_append.mp present
    have order : (before ++ row :: after).Perm (row :: (before ++ after)) := List.perm_middle
    have bound := order.length_eq
    rw [List.length_cons] at bound
    have moved := ((order.map driver.target).symm.cons (driver.source row)).trans
      (balanced.trans ((order.map driver.source).cons _))
    have tail := (moved.trans (List.Perm.swap _ _ _)).cons_inv
    obtain ⟨history, localRun, length, packets⟩ :=
      smaller (before ++ after) (driver.target row) (by omega) tail
    refine ⟨row.batch :: history, .step row.valid localRun, ?_, ?_⟩
    · simp only [target, source, List.length_cons] at *
      omega
    · exact (order.map driver.packet).trans (packets.cons _)

private theorem build {start history result} (run : driver.Local start history result) (index : Nat) :
    ∃ rows, driver.Balance (index, start) (index + history.length, .inr result) rows ∧
      rows.map (driver.packet (Store := Store)) = numbered history index := by
  induction run generalizing index with
  | finish result => exact ⟨[], .refl _, rfl⟩
  | @step hot next batch rest result valid _ inductionHypothesis =>
    obtain ⟨rows, balance, packets⟩ := inductionHypothesis (index + 1)
    refine ⟨⟨index, hot, next, batch, valid⟩ :: rows, ?_, ?_⟩
    · rw [List.length_cons, show index + (rest.length + 1) = index + 1 + rest.length by omega]
      exact (balance.cons (index, .inl hot)).trans (.swap _ _ _)
    · exact congrArg (List.cons _) packets

abbrev Message (Query : Type) (Reply : Query → Type) (Store : Type) :=
  Bus.Packet (Batch Query Reply) (Store × Store)

abbrev table (Store : Type) : Network (Judgment Hot Result Store)
    (Message Query Reply Store) (Ticket Hot Result) where
  Visit := (Judgment Hot Result Store × Nat) ⊕ driver.Row
  count := driver.count + 1
  tag := Sum.elim (fun _ => 0) (fun row => (driver.tag row.hot).succ)
  sends _ := 2
  receives := Fin.cases 2 (fun _ => 1)
  check _ := True
  ports
    | .inl (claim, last) =>
      { consume := [claim], produce := [(.inr (claim.initial, claim.finalState), last)]
        send := [(0, .inl claim.argument)], receive := [(last, .inr claim.result)] }
    | .inr row => { produce := [driver.packet row], send := [driver.target row],
                    receive := [driver.source row] }

private theorem singles {A B : Type} (items : List A) (value : A → B) :
    (items.flatMap fun item => [value item]) = items.map value := by
  induction items <;> simp_all

private theorem grouped (claim : Judgment Hot Result Store)
    (messages : List (Message Query Reply Store))
    (bounds : List (Judgment Hot Result Store × Nat)) (rows : List (driver.Row)) :
    (driver.table Store).realizes [claim] messages (Tagged.tag bounds rows) ↔
    ∃ last, bounds = [(claim, last)] ∧
      ((Sum.inr (claim.initial, claim.finalState), last) :: rows.map driver.packet).Perm messages ∧
      driver.Balance (0, .inl claim.argument) (last, .inr claim.result) rows := by
  have valid : ∀ visit, (driver.table Store).valid visit := by
    intro visit
    cases visit <;> exact ⟨trivial, rfl, rfl⟩
  cases bounds with
  | nil =>
    have empty : (rows.flatMap fun _ => ([] : List (Judgment Hot Result Store))) = [] := by
      induction rows <;> simp_all
    simp [Network.realizes, valid, Tagged.tag, List.flatMap_map, table, empty, List.perm_singleton]
  | cons bound rest =>
    rcases bound with ⟨other, index⟩
    cases rest <;> simp [Network.realizes, valid, Tagged.tag, List.flatMap_map, table,
      singles, List.perm_singleton, Balance]
    constructor
    · rintro ⟨rfl, runs⟩
      exact ⟨_, ⟨rfl, rfl⟩, runs⟩
    · rintro ⟨_, ⟨rfl, rfl⟩, runs⟩
      exact ⟨rfl, runs⟩

private theorem trailer (history : List (Batch Query Reply)) (ends : Store × Store) :
    (Bus.canonical history ends).Perm ((Sum.inr ends, history.length) :: numbered history 0) := by
  simp only [Bus.canonical, List.zipIdx_append, List.length_map, Nat.zero_add,
    List.zipIdx_cons, List.zipIdx_nil, numbered]
  exact List.perm_append_singleton _ _

theorem table_iff (claim : Judgment Hot Result Store) (messages : List (Message Query Reply Store)) :
    (driver.table Store).accepts [claim] messages ↔
    ∃ history, driver.Local (.inl claim.argument) history claim.result ∧
      messages.Perm (Bus.canonical history (claim.initial, claim.finalState)) := by
  constructor
  · rintro ⟨visits, valid⟩
    obtain ⟨last, _, output, balance⟩ := (driver.grouped claim messages _ _).mp
      (((driver.table Store).reorder (Network.partition visits)).mp valid)
    obtain ⟨history, run, length, order⟩ := driver.follow (Store := Store) _ _ _ _ balance
    simp only [Nat.zero_add] at length
    subst last
    exact ⟨history, run, output.symm.trans ((order.cons _).trans (trailer _ _).symm)⟩
  · rintro ⟨history, run, output⟩
    obtain ⟨rows, balance, order⟩ := driver.build (Store := Store) run 0
    rw [Nat.zero_add] at balance
    refine ⟨_, (driver.grouped claim messages [(claim, history.length)] rows).mpr
      ⟨_, rfl, ?_, balance⟩⟩
    rw [order]
    exact (output.trans (trailer _ _)).symm

def handler (ops : (query : Query) → Store → Reply query × Store) :
    Script.Handler Reply Store :=
  fun request store => some (ops request store)

def protocol (ops : (query : Query) → Store → Reply query × Store) : Protocol (Message Query Reply Store) where
  domain messages := ∃ history endpoints, messages.Perm (Bus.canonical history endpoints)
  accepts messages := ∃ history endpoints, messages.Perm (Bus.canonical history endpoints) ∧
    Run (Run (Script.step (handler ops))) endpoints.1 history endpoints.2

def program (ops : (query : Query) → Store → Reply query × Store) :
    IR4 (Judgment Hot Result Store) (protocol ops) (Ticket Hot Result) where
  table := driver.table Store
  shape claim messages accepts := by
    obtain ⟨history, _, order⟩ := (driver.table_iff claim messages).mp accepts
    exact ⟨history, _, order⟩

variable (ops : (query : Query) → Store → Reply query × Store)

/-- Fuel counts visits. Exhaustion leaves the claim undecided. -/
def execute : Nat → Hot ⊕ Result → Store → Option (Result × Store)
  | _, .inr result, store => some (result, store)
  | 0, .inl _, _ => none
  | fuel + 1, .inl hot, store =>
    match Script.run (handler ops) store (driver.body hot) with
    | none => none
    | some (next, after, _) => execute fuel next after

private theorem execute_iff (fuel : Nat) (start : Hot ⊕ Result)
    (initial : Store) (result : Result) (finalState : Store) :
    driver.execute ops fuel start initial = some (result, finalState) ↔
    ∃ history, history.length ≤ fuel ∧ driver.Local start history result ∧
      Run (Run (Script.step (handler ops))) initial history finalState := by
  induction fuel generalizing start initial <;> cases start
  case zero.inl =>
    simp only [execute, reduceCtorEq, false_iff]
    rintro ⟨history, length, localRun, _⟩
    cases localRun
    simp at length
  case zero.inr | succ.inr =>
    constructor
    · simp only [execute, Option.some.injEq, Prod.mk.injEq]
      rintro ⟨rfl, rfl⟩
      exact ⟨[], Nat.zero_le _, .finish _, .nil _⟩
    · rintro ⟨_, _, localRun, run⟩
      cases localRun
      cases run
      rfl
  case succ.inl fuel smaller hot =>
    rw [execute]
    constructor
    · intro execution
      split at execution
      · contradiction
      next next after batch equation =>
        obtain ⟨localStep, effects⟩ := (Script.coupled ..).mp equation
        obtain ⟨history, bound, localRun, run⟩ := (smaller next after).mp execution
        exact ⟨batch :: history, Nat.succ_le_succ bound,
          .step localStep localRun, .cons effects run⟩
    · rintro ⟨_, bound, localRun, run⟩
      cases localRun with
      | step localStep tail =>
        cases run with
        | cons effects rest =>
          rw [(Script.coupled ..).mpr ⟨localStep, effects⟩]
          exact (smaller _ _).mpr ⟨_, Nat.le_of_succ_le_succ bound, tail, rest⟩

theorem program_iff (claim : Judgment Hot Result Store) :
    (driver.program ops).accepts claim ↔
      ∃ fuel, driver.execute ops fuel (.inl claim.argument) claim.initial =
        some (claim.result, claim.finalState) := by
  constructor
  · rintro ⟨messages, emits, _, _, order, run⟩
    obtain ⟨history, localRun, numbering⟩ := (driver.table_iff claim messages).mp emits
    obtain ⟨rfl, rfl⟩ := Bus.packet_unique (numbering.symm.trans order)
    exact ⟨history.length, (driver.execute_iff ops ..).mpr ⟨history, Nat.le_refl _, localRun, run⟩⟩
  · rintro ⟨fuel, execution⟩
    obtain ⟨history, _, localRun, run⟩ := (driver.execute_iff ops ..).mp execution
    exact ⟨_, (driver.table_iff claim _).mpr ⟨_, localRun, .refl _⟩,
      history, (claim.initial, claim.finalState), .refl _, run⟩

theorem deterministic {argument : Hot} {initial firstFinal secondFinal : Store}
    {firstResult secondResult : Result}
    (first : (driver.program ops).accepts ⟨argument, firstResult, initial, firstFinal⟩)
    (second : (driver.program ops).accepts ⟨argument, secondResult, initial, secondFinal⟩) :
    firstResult = secondResult ∧ firstFinal = secondFinal := by
  obtain ⟨left, firstRun⟩ := (driver.program_iff ops _).mp first
  obtain ⟨right, secondRun⟩ := (driver.program_iff ops _).mp second
  have extend : ∀ {fuel result finalState}, fuel ≤ left + right →
      driver.execute ops fuel (.inl argument) initial = some (result, finalState) →
      driver.execute ops (left + right) (.inl argument) initial = some (result, finalState) := by
    intro fuel result finalState bound execution
    obtain ⟨history, length, localRun, run⟩ := (driver.execute_iff ops ..).mp execution
    exact (driver.execute_iff ops ..).mpr ⟨history, Nat.le_trans length bound, localRun, run⟩
  exact Prod.mk.inj (Option.some.inj ((extend (Nat.le_add_right ..) firstRun).symm.trans
    (extend (Nat.le_add_left ..) secondRun)))

end Driver
end ZkEvm.Lowering
