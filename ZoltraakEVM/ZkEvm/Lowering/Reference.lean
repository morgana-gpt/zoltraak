import ZkEvm.Lowering.Protocol

/-! A baseline implementation for any deterministic handler. Each private
ticket contains the complete state. This establishes realizability at the
typed level without assuming a compact encoding of the state. -/
set_option autoImplicit false
namespace ZkEvm.Lowering.Reference

variable {Request State : Type} {Reply : Request → Type}

structure Visit (Reply : Request → Type) (State : Type) where
  packet : Packet Reply State
  before : State
  after : State

def receipt (visit : Visit Reply State) := (visit.packet.2, visit.before)

def issue (visit : Visit Reply State) : Nat × State :=
  match visit.packet.1 with
  | .inl _ => (visit.packet.2 + 1, visit.after)
  | .inr _ => (0, visit.after)

variable (handler : Script.Handler Reply State)

def check (visit : Visit Reply State) : Prop :=
  match visit.packet.1 with
  | .inl operation => Script.step handler visit.before operation visit.after
  | .inr endpoints => visit.before = endpoints.2 ∧ visit.after = endpoints.1

abbrev table : Network (Packet Reply State) Empty (Nat × State) where
  count := 1
  Visit := Visit Reply State
  tag _ := 0
  sends _ := 1
  receives _ := 2
  check := check handler
  ports visit := {consume := [visit.packet], send := [issue visit], receive := [receipt visit]}

private theorem normal (visits : List (Visit Reply State)) (messages : List (Packet Reply State)) :
    (table handler).realizes messages [] visits ↔
      (∀ visit ∈ visits, check handler visit) ∧
      (visits.map Visit.packet).Perm messages ∧
      (visits.map issue).Perm (visits.map receipt) := by
  have single {Target : Type} (extract : Visit Reply State → Target) :
      (visits.flatMap fun visit => [extract visit]) = visits.map extract := by
    induction visits <;> simp_all
  have empty : (visits.flatMap fun _ => ([] : List Empty)) = [] := by
    induction visits <;> simp_all
  simp [Network.realizes, Network.valid, table, single, empty]

/-- Follow the unique numbered request at each index. The order of the
component visits is irrelevant. The trailer seeds the first ticket. -/
private theorem sound {history : List (Sigma Reply)} {initial finalState : State}
    {visits : List (Visit Reply State)}
    (checks : ∀ visit ∈ visits, check handler visit)
    (numbering : (visits.map Visit.packet).Perm (Bus.canonical history (initial, finalState)))
    (balance : (visits.map issue).Perm (visits.map receipt)) :
    Run (Script.step handler) initial history finalState := by
  let stream := history.map (Sum.inl (β := State × State)) ++ [.inr (initial, finalState)]
  have atIndex : ∀ visit ∈ visits, stream[visit.packet.2]? = some visit.packet.1 := by
    intro visit present
    exact List.mem_zipIdx_iff_getElem?.mp
      (numbering.mem_iff.mp (List.mem_map.mpr ⟨visit, present, rfl⟩))
  have start : (0, initial) ∈ visits.map issue := by
    have terminal : (Sum.inr (initial, finalState), history.length) ∈ stream.zipIdx := by
      apply List.mem_zipIdx_iff_getElem?.mpr
      simp [stream]
    obtain ⟨visit, present, packet⟩ := List.mem_map.mp (numbering.mem_iff.mpr terminal)
    have valid := checks visit present
    simp [check, packet] at valid
    exact List.mem_map.mpr ⟨visit, present, by simp [issue, packet, valid.2]⟩
  suffices follow : ∀ (rest : List (Sigma Reply)) (index : Nat) (current : State),
      (∀ offset, stream[index + offset]? =
        (rest.map Sum.inl ++ [.inr (initial, finalState)])[offset]?) →
      (index, current) ∈ visits.map issue →
      Run (Script.step handler) current rest finalState by
    exact follow history 0 initial (by intro offset; simp [stream]) start
  intro rest
  induction rest with
  | nil =>
    intro index current agrees ticket
    obtain ⟨visit, present, same⟩ := List.mem_map.mp (balance.mem_iff.mp ticket)
    obtain ⟨position, before⟩ := Prod.mk.inj same
    have cell := atIndex visit present
    have head := agrees 0
    simp at head
    simp [position, head] at cell
    have valid := checks visit present
    simp [check, ← cell, before] at valid
    rw [valid.1]; exact .nil _
  | cons operation rest inductionHypothesis =>
    intro index current agrees ticket
    obtain ⟨visit, present, same⟩ := List.mem_map.mp (balance.mem_iff.mp ticket)
    obtain ⟨position, before⟩ := Prod.mk.inj same
    have cell := atIndex visit present
    have head := agrees 0
    simp at head
    simp [position, head] at cell
    have valid := checks visit present
    simp [check, ← cell, before] at valid
    refine .cons valid (inductionHypothesis (index + 1) visit.after ?_ ?_)
    · intro offset
      simpa [Nat.add_assoc, Nat.add_comm 1] using agrees (offset + 1)
    · exact List.mem_map.mpr ⟨visit, present, by simp [issue, ← cell, position]⟩

private theorem assemble {history : List (Sigma Reply)} {current finalState : State}
    (run : Run (Script.step handler) current history finalState) (initial : State) (index : Nat) :
    ∃ visits : List (Visit Reply State),
      (∀ visit ∈ visits, check handler visit) ∧
      visits.map Visit.packet =
        (history.map Sum.inl ++ [Sum.inr (initial, finalState)]).zipIdx index ∧
      (index, current) :: visits.map issue = visits.map receipt ++ [(0, initial)] := by
  induction run generalizing index with
  | nil boundary =>
    exact ⟨[⟨(.inr (initial, boundary), index), boundary, initial⟩],
      by simp [check], rfl, rfl⟩
  | @cons before operation after tail last valid _ inductionHypothesis =>
    obtain ⟨visits, checked, numbered, chain⟩ := inductionHypothesis (index + 1)
    refine ⟨⟨(.inl operation, index), before, after⟩ :: visits, ?_, ?_, ?_⟩
    · exact List.forall_mem_cons.mpr ⟨valid, checked⟩
    · simp only [List.map_cons, numbered, List.cons_append, List.zipIdx_cons]
    · exact congrArg (List.cons (index, before)) chain

theorem fits {history : List (Sigma Reply)} {initial finalState : State}
    (run : Run (Script.step handler) initial history finalState) {messages : List (Packet Reply State)}
    (order : messages.Perm (Bus.canonical history (initial, finalState))) :
    (table handler).Fits messages [] (history.length + 1) := by
  obtain ⟨visits, checks, numbered, chain⟩ := assemble handler run initial 0
  have balance : (visits.map issue).Perm (visits.map receipt) :=
    (List.Perm.trans (.of_eq chain) (List.perm_append_singleton _ _)).cons_inv
  refine ⟨visits, (normal handler _ _).mpr
    ⟨checks, (List.Perm.of_eq numbered).trans order.symm, balance⟩, ?_⟩
  have length := congrArg List.length numbered
  simp at length; exact Nat.le_of_eq length

def implementation : Resource (interaction handler) (Nat × State) where
  table := table handler
  correct := by
    rintro messages ⟨history, ⟨initial, finalState⟩, order⟩
    constructor
    · rintro ⟨visits, accepted⟩
      obtain ⟨checks, numbered, balance⟩ := (normal handler _ _).mp accepted
      exact ⟨history, (initial, finalState), order,
        sound handler checks (numbered.trans order) balance⟩
    · rintro ⟨actual, ⟨before, after⟩, permutation, run⟩
      obtain ⟨visits, accepted, _⟩ := fits handler run permutation
      exact ⟨visits, accepted⟩

end ZkEvm.Lowering.Reference
