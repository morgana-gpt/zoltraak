import ZkEvm.Tagged

/-! An open fixed-port component table. Inputs can only be consumed, outputs
can only be produced. Each table has a separate private message type. -/
set_option autoImplicit false
namespace ZkEvm.Lowering

structure Ports (Input Output Private : Type) where
  consume : List Input := []
  produce : List Output := []
  send : List Private := []
  receive : List Private := []

structure Network (Input Output Private : Type) where
  count : Nat
  Visit : Type
  tag : Visit → Fin count
  sends : Fin count → Nat
  receives : Fin count → Nat
  ports : Visit → Ports Input Output Private
  check : Visit → Prop

variable {Input Output Private Wire Left Right : Type}

namespace Network
variable (table : Network Input Output Private)

/-- Width checks are part of acceptance, even for a user-supplied table. -/
def valid (visit : table.Visit) : Prop :=
  let ports := table.ports visit
  table.check visit ∧
    ports.produce.length + ports.send.length = table.sends (table.tag visit) ∧
    ports.consume.length + ports.receive.length = table.receives (table.tag visit)

def realizes (inputs : List Input) (outputs : List Output) (visits : List table.Visit) : Prop :=
  (∀ visit ∈ visits, table.valid visit) ∧
  (visits.flatMap fun visit => (table.ports visit).consume).Perm inputs ∧
  (visits.flatMap fun visit => (table.ports visit).produce).Perm outputs ∧
  (visits.flatMap fun visit => (table.ports visit).send).Perm
    (visits.flatMap fun visit => (table.ports visit).receive)

def accepts (inputs : List Input) (outputs : List Output) : Prop :=
  ∃ visits, table.realizes inputs outputs visits

/-- Optional bound on an honest witness. It places no obligation on the
number of redundant visits an adversarial witness might contain. -/
def Fits (inputs : List Input) (outputs : List Output) (budget : Nat) : Prop :=
  ∃ visits, table.realizes inputs outputs visits ∧ visits.length ≤ budget

variable (client : Network Input Wire Left) (service : Network Wire Output Right)

/-- Only the client's outputs and the service's inputs acquire the middle flag.
Both original private alphabets survive under different outer tags. -/
abbrev link : Network Input Output (Left ⊕ Wire ⊕ Right) where
  count := client.count + service.count
  Visit := client.Visit ⊕ service.Visit
  tag := Sum.elim (fun visit => Fin.castAdd service.count (client.tag visit))
    (fun visit => Fin.natAdd client.count (service.tag visit))
  sends := Fin.addCases client.sends service.sends
  receives := Fin.addCases client.receives service.receives
  check := Sum.elim client.check service.check
  ports := fun visit => match visit with
    | .inl clientVisit =>
      let ports := client.ports clientVisit
      {consume := ports.consume
       send := Tagged.tag ports.send (ports.produce.map Sum.inl)
       receive := ports.receive.map Sum.inl}
    | .inr serviceVisit =>
      let ports := service.ports serviceVisit
      {produce := ports.produce
       send := (ports.send.map Sum.inr).map Sum.inr
       receive := (Tagged.tag ports.consume ports.receive).map Sum.inr}

private theorem widthsLeft (visit : client.Visit) :
    (link client service).valid (.inl visit) ↔ client.valid visit := by
  simp [valid, Tagged.tag, Nat.add_comm]

private theorem widthsRight (visit : service.Visit) :
    (link client service).valid (.inr visit) ↔ service.valid visit := by
  simp [valid, Tagged.tag]

private theorem splitValid (visits : List (client.Visit ⊕ service.Visit)) :
    (∀ visit ∈ visits, (link client service).valid visit) ↔
      (∀ visit ∈ visits.filterMap Sum.getLeft?, client.valid visit) ∧
      (∀ visit ∈ visits.filterMap Sum.getRight?, service.valid visit) := by
  induction visits with
  | nil => simp
  | cons visit rest inductionHypothesis =>
    rw [List.forall_mem_cons, inductionHypothesis]
    cases visit <;> simp only [List.filterMap_cons, Sum.getLeft?, Sum.getRight?,
      List.forall_mem_cons, widthsLeft, widthsRight, and_left_comm, and_assoc]

variable {First Second Item : Type}

/-- Sorting by a disjoint flag loses no messages. -/
theorem partition (messages : List (First ⊕ Second)) :
    messages.Perm (Tagged.tag (messages.filterMap Sum.getLeft?) (messages.filterMap Sum.getRight?)) := by
  induction messages with
  | nil => exact .refl _
  | cons message rest inductionHypothesis =>
    cases message with
    | inl first =>
      simpa only [Tagged.tag,List.filterMap_cons,Sum.getLeft?,Sum.getRight?,List.map_cons,List.cons_append] using inductionHypothesis.cons (Sum.inl first)
    | inr second =>
      refine (inductionHypothesis.cons (Sum.inr second)).trans ?_
      simp only [Tagged.tag, List.filterMap_cons, Sum.getLeft?, Sum.getRight?, List.map_cons]
      exact List.perm_append_comm_assoc [_] _ _

theorem gather (visits : List Item) (left : Item → List First) (right : Item → List Second) :
    (visits.flatMap fun visit => Tagged.tag (left visit) (right visit)).Perm
      (Tagged.tag (visits.flatMap left) (visits.flatMap right)) := by
  induction visits with
  | nil => exact .refl _
  | cons visit rest inductionHypothesis =>
    refine (List.Perm.append_left _ inductionHypothesis).trans ?_
    simp only [Tagged.tag, List.flatMap_cons, List.map_append, List.append_assoc]
    exact List.Perm.append_left _ (List.perm_append_comm_assoc _ _ _)

theorem moveBalance {sent received sortedSent sortedReceived : List Item}
    (sendOrder : sent.Perm sortedSent) (receiveOrder : received.Perm sortedReceived) :
    sent.Perm received ↔ sortedSent.Perm sortedReceived :=
  ⟨fun balance => sendOrder.symm.trans (balance.trans receiveOrder),
   fun balance => sendOrder.trans (balance.trans receiveOrder.symm)⟩

theorem tagBalance (first second : List First) (third fourth : List Second) :
    (Tagged.tag first third).Perm (Tagged.tag second fourth) ↔
      first.Perm second ∧ third.Perm fourth :=
  Tagged.merge_iff ⟨first, second⟩ ⟨third, fourth⟩

theorem reorder {inputs : List Input} {outputs : List Output}
    {visits other : List table.Visit} (ordering : visits.Perm other) :
    table.realizes inputs outputs visits ↔ table.realizes inputs outputs other := by
  unfold realizes
  simp only [ordering.mem_iff]
  exact and_congr_right fun _ => and_congr
    (moveBalance (ordering.flatMap_right _) (.refl _))
    (and_congr (moveBalance (ordering.flatMap_right _) (.refl _))
      (moveBalance (ordering.flatMap_right _) (ordering.flatMap_right _)))

private theorem grouped (inputs : List Input) (outputs : List Output)
    (front : List client.Visit) (back : List service.Visit) :
    (link client service).realizes inputs outputs (Tagged.tag front back) ↔
      ∃ messages, client.realizes inputs messages front ∧ service.realizes messages outputs back := by
  let clientOut := fun visit => (client.ports visit).produce
  let clientSend := fun visit => (client.ports visit).send
  let serviceIn := fun visit => (service.ports visit).consume
  let serviceReceive := fun visit => (service.ports visit).receive
  let serviceSend := fun visit => (service.ports visit).send
  let clientReceive := fun visit => (client.ports visit).receive
  have sent := (gather front clientSend (fun visit =>
      (clientOut visit).map (Sum.inl (β := Right)))).append
    (List.Perm.refl (((back.flatMap serviceSend).map (Sum.inr (α := Wire))).map
      (Sum.inr (α := Left))))
  have received := (List.Perm.refl ((front.flatMap clientReceive).map (Sum.inl (β := Wire ⊕ Right)))).append
    ((gather back serviceIn serviceReceive).map (Sum.inr (α := Left)))
  have split := moveBalance sent received
  simp only [Tagged.tag, ← List.map_flatMap, List.map_append, List.append_assoc] at split
  have flags := tagBalance (front.flatMap clientSend) (front.flatMap clientReceive)
    (Tagged.tag (front.flatMap clientOut) (back.flatMap serviceSend))
    (Tagged.tag (back.flatMap serviceIn) (back.flatMap serviceReceive))
  rw [tagBalance (front.flatMap clientOut)] at flags
  simp only [Tagged.tag, List.map_append] at flags
  have separate := split.trans flags
  unfold realizes
  rw [splitValid]
  have emptyMap {Source Target : Type} (rows : List Source) :
      (rows.flatMap fun _ => ([] : List Target)) = [] := by
    induction rows <;> simp_all only [List.flatMap_cons, List.flatMap_nil, List.nil_append]
  have frontOnly : (Tagged.tag front back).filterMap Sum.getLeft? = front := by
    simp [Tagged.tag, List.filterMap_append, List.filterMap_map, Function.comp_def]
  have backOnly : (Tagged.tag front back).filterMap Sum.getRight? = back := by
    simp [Tagged.tag, List.filterMap_append, List.filterMap_map, Function.comp_def]
  rw [frontOnly, backOnly]
  simp only [Tagged.tag, List.flatMap_append, List.flatMap_map, emptyMap, List.append_nil,
    List.nil_append, ← List.map_flatMap]
  constructor
  · rintro ⟨⟨clientValid, serviceValid⟩, consumed, produced, balanced⟩
    obtain ⟨leftBalance, shared, rightBalance⟩ := separate.mp balanced
    exact ⟨_, ⟨clientValid, consumed, shared, leftBalance⟩,
      serviceValid, .refl _, produced, rightBalance⟩
  · rintro ⟨_, ⟨clientValid, consumed, sentWire, leftBalance⟩,
      serviceValid, receivedWire, produced, rightBalance⟩
    exact ⟨⟨clientValid, serviceValid⟩, consumed, produced,
      separate.mpr ⟨leftBalance, sentWire.trans receivedWire.symm, rightBalance⟩⟩

/-- Separation for arbitrary clients, even with interleaved visits. -/
theorem link_iff (inputs : List Input) (outputs : List Output) :
    (link client service).accepts inputs outputs ↔
      ∃ messages, client.accepts inputs messages ∧ service.accepts messages outputs := by
  constructor
  · rintro ⟨visits, valid⟩
    obtain ⟨messages, front, back⟩ := (grouped client service inputs outputs _ _).mp
      (((link client service).reorder (partition visits)).mp valid)
    exact ⟨messages, ⟨_, front⟩, _, back⟩
  · rintro ⟨messages, ⟨front, clientRun⟩, ⟨back, serviceRun⟩⟩
    exact ⟨_, (grouped client service inputs outputs front back).mpr
      ⟨messages, clientRun, serviceRun⟩⟩

theorem link_budget {inputs : List Input} {messages : List Wire} {outputs : List Output}
    {clientBudget serviceBudget : Nat} (clientFits : client.Fits inputs messages clientBudget)
    (serviceFits : service.Fits messages outputs serviceBudget) :
    (link client service).Fits inputs outputs (clientBudget + serviceBudget) := by
  obtain ⟨front, clientRun, frontBound⟩ := clientFits
  obtain ⟨back, serviceRun, backBound⟩ := serviceFits
  exact ⟨_, (grouped client service inputs outputs front back).mpr ⟨messages, clientRun, serviceRun⟩,
    by simpa [Tagged.tag] using Nat.add_le_add frontBound backBound⟩

end Network
end ZkEvm.Lowering
