import ZkEvm.Lowering.Pure

/-! Discharge pure subcalls without touching the ordered resource protocol. -/
set_option autoImplicit false
namespace ZkEvm.Lowering

namespace Network
variable {Event Call Private : Type} (helpers : Network Call Empty Private)

/-- Forward each protocol packet once. The other input flag belongs to the
pure helper table, which cannot emit a protocol packet. -/
abbrev relay (Event : Type) : Network (Event ⊕ Call) Event Private where
  count := helpers.count + 1
  Visit := Event ⊕ helpers.Visit
  tag := Sum.elim (fun _ => 0) (fun visit => (helpers.tag visit).succ)
  sends := Fin.cases 1 helpers.sends
  receives := Fin.cases 1 helpers.receives
  check := Sum.elim (fun _ => True) helpers.check
  ports := fun visit => match visit with
    | .inl message => {consume := [.inl message], produce := [message]}
    | .inr helper =>
      let ports := helpers.ports helper
      {consume := ports.consume.map Sum.inr, send := ports.send, receive := ports.receive}

private theorem noOutputs (messages : List Empty) : messages = [] := by
  cases messages with
  | nil => rfl
  | cons impossible => exact nomatch impossible

private theorem relayValid (visit : helpers.Visit) :
    (helpers.relay Event).valid (.inr visit) ↔ helpers.valid visit := by
  simp [valid, noOutputs (helpers.ports visit).produce]

private theorem noneSent {Source Target : Type} (visits : List Source) :
    (visits.flatMap fun _ => ([] : List Target)) = [] := by
  induction visits <;> simp_all

private theorem relayGrouped (messages : List (Event ⊕ Call)) (outputs events : List Event)
    (visits : List helpers.Visit) :
    (helpers.relay Event).realizes messages outputs (Tagged.tag events visits) ↔
    events.Perm outputs ∧ helpers.realizes (messages.filterMap Sum.getRight?) [] visits ∧
      events.Perm (messages.filterMap Sum.getLeft?) := by
  have valid : (∀ entry ∈ Tagged.tag events visits, (helpers.relay Event).valid entry) ↔
      ∀ visit ∈ visits, helpers.valid visit := by
    rw [Tagged.tag, List.forall_mem_append, List.forall_mem_map, List.forall_mem_map]
    simp only [relayValid]
    exact and_iff_right (by intro event _; exact ⟨trivial, rfl, rfl⟩)
  have consumed := (moveBalance (List.Perm.refl
    (Tagged.tag events (visits.flatMap fun visit => (helpers.ports visit).consume)))
    (partition messages)).trans (tagBalance _ _ _ _)
  have singletonMap {Source Target : Type} (items : List Source) (transform : Source → Target) :
      (items.flatMap fun item => [transform item]) = items.map transform := by
    induction items <;> simp_all
  unfold realizes
  rw [valid]
  have empty : (visits.flatMap fun visit => (helpers.ports visit).produce) = [] := noOutputs _
  rw [empty]
  simp only [Tagged.tag, List.flatMap_append, List.flatMap_map, ← List.map_flatMap, noneSent,
    List.nil_append, List.append_nil, singletonMap]
  have identityMap : events.map (fun item => item) = events := List.map_id events
  rw [identityMap]
  constructor
  · rintro ⟨checks, order, passed, balance⟩
    obtain ⟨eventsMatch, callsMatch⟩ := consumed.mp order
    exact ⟨passed, ⟨checks, callsMatch, .refl _, balance⟩, eventsMatch⟩
  · rintro ⟨passed, ⟨checks, callsMatch, _, balance⟩, eventsMatch⟩
    exact ⟨checks, consumed.mpr ⟨eventsMatch, callsMatch⟩, passed, balance⟩

theorem relay_iff (messages : List (Event ⊕ Call)) (outputs : List Event) :
    (helpers.relay Event).accepts messages outputs ↔
      outputs.Perm (messages.filterMap Sum.getLeft?) ∧
      helpers.accepts (messages.filterMap Sum.getRight?) [] := by
  constructor
  · rintro ⟨visits, valid⟩
    obtain ⟨passed, checked, eventsMatch⟩ :=
      (helpers.relayGrouped messages outputs _ _).mp
        (((helpers.relay Event).reorder (partition visits)).mp valid)
    exact ⟨passed.symm.trans eventsMatch, _, checked⟩
  · rintro ⟨order, visits, valid⟩
    exact ⟨_, (helpers.relayGrouped messages outputs outputs visits).mpr
      ⟨.refl _, valid, order⟩⟩
end Network

variable {Input Result State Request Argument Answer Private HelperPrivate : Type}
  {Reply : Request → Type} {function : FunctionIR Reply Input Result}
  {helper : Argument → Answer}

/-- A caller may rely on the mathematical graph of its helper. The helper
proof is supplied separately, once for every invocation in any batch. -/
structure WithCalls (function : FunctionIR Reply Input Result) (helper : Argument → Answer)
    (State Private : Type) where
  table : Network (Judgment Input Result State) (Packet Reply State ⊕ Argument × Answer) Private
  correct : ∀ claim (packetsOut : List (Packet Reply State)),
    (∃ messages, table.accepts [claim] messages ∧
      packetsOut.Perm (messages.filterMap Sum.getLeft?) ∧
      ∀ call ∈ messages.filterMap Sum.getRight?, graph helper call) ↔
    ∃ history, Script.Local (function claim.argument) claim.result history ∧
      packetsOut.Perm (packets claim history)

def WithCalls.install (caller : WithCalls function helper State Private)
    (children : PureWitness helper HelperPrivate) :
    FunctionWitness function State
      (Private ⊕ (Packet Reply State ⊕ Argument × Answer) ⊕ HelperPrivate) where
  table := caller.table.link (children.table.relay _)
  correct := by
    intro claim outputs
    rw [Network.link_iff, ← caller.correct claim outputs]
    apply exists_congr
    intro messages
    rw [Network.relay_iff, children.correct _ trivial]
    rfl

end ZkEvm.Lowering
