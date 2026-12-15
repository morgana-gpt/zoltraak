import ZkEvm.Lowering.InlineMemory
import Integration.Visits
import ZkEvm.Lowering.Ownership
import ZkEvm.Lowering.Helpers
/-! Present each open network as an upstream fixed-port component table. -/
set_option autoImplicit false
namespace ZkEvm.Lowering.Network
open RCSModel.AbstractPermCS ZkEvm.Integration

variable {Input Output Private : Type} (table : Network Input Output Private)

abbrev Message (Input Output Private : Type) := Input ⊕ Output ⊕ Private

def out (visit : table.Visit) : List (Message Input Output Private) :=
  (Tagged.tag (table.ports visit).produce (table.ports visit).send).map Sum.inr

def inp (visit : table.Visit) : List (Message Input Output Private) :=
  Tagged.tag (table.ports visit).consume ((table.ports visit).receive.map Sum.inr)

def program : Program (Message Input Output Private) table.count :=
  fun tag => {
    n_send := table.sends tag
    n_receive := table.receives tag
    relation := fun ports => ∃ visit, table.tag visit = tag ∧ table.valid visit ∧
      List.ofFn ports.send = table.out visit ∧ List.ofFn ports.receive = table.inp visit }

def statement (inputs : List Input) (outputs : List Output) :
    Statement (Message Input Output Private) where
  publicSend := ↑(inputs.map (Sum.inl (β := Output ⊕ Private)))
  publicReceive := ↑((outputs.map (Sum.inl (β := Private))).map (Sum.inr (α := Input)))

private theorem enumerate {Payload : Type} (messages : List Payload) (width : Nat)
    (arity : messages.length = width) :
    ∃ ports : Fin width → Payload, List.ofFn ports = messages := by
  subst width
  exact ⟨fun index => messages[index.val], List.ofFn_getElem⟩

def presentation : Presentation table.program table.Visit where
  id := table.tag
  valid := table.valid
  out := table.out
  inp := table.inp
  read := fun _ _ proof => proof
  make := by
    rintro _ visit rfl valid
    obtain ⟨send, sent⟩ := enumerate (table.out visit) (table.sends (table.tag visit))
      (by simpa [out, Tagged.tag] using valid.2.1)
    obtain ⟨receive, received⟩ := enumerate (table.inp visit) (table.receives (table.tag visit))
      (by simpa [inp, Tagged.tag] using valid.2.2)
    exact ⟨⟨send, receive⟩, ⟨visit, rfl, valid, sent, received⟩, sent, received⟩

private theorem split (inputs : List Input) (outputs : List Output) (visits : List table.Visit) :
    (statement (Private := Private) inputs outputs).publicSend + ↑(visits.flatMap table.out) =
      (statement (Private := Private) inputs outputs).publicReceive + ↑(visits.flatMap table.inp) ↔
    (visits.flatMap fun visit => (table.ports visit).consume).Perm inputs ∧
    (visits.flatMap fun visit => (table.ports visit).produce).Perm outputs ∧
    (visits.flatMap fun visit => (table.ports visit).send).Perm
      (visits.flatMap fun visit => (table.ports visit).receive) := by
  let consume := fun visit => (table.ports visit).consume
  let produce := fun visit => (table.ports visit).produce
  let send := fun visit => (table.ports visit).send
  let receive := fun visit => (table.ports visit).receive
  have sent := List.Perm.append_left (inputs.map Sum.inl)
    ((gather visits produce send).map (Sum.inr (α := Input)))
  have received := List.Perm.append_left ((outputs.map (Sum.inl (β := Private))).map
    (Sum.inr (α := Input)))
    (gather visits consume (fun visit => (receive visit).map (Sum.inr (α := Output))))
  have order := moveBalance sent received
  have flags := tagBalance inputs (visits.flatMap consume)
    (Tagged.tag (visits.flatMap produce) (visits.flatMap send))
    (Tagged.tag outputs (visits.flatMap receive))
  rw [tagBalance (visits.flatMap produce)] at flags
  unfold statement
  dsimp only
  rw [Multiset.coe_add, Multiset.coe_add, Multiset.coe_eq_coe]
  simp only [Tagged.tag, List.map_append, ← List.map_flatMap] at order flags
  have separated := order.trans ((moveBalance (.refl _)
    (List.perm_append_comm_assoc _ _ _)).trans flags)
  rw [List.map_flatMap] at separated
  exact separated.trans (and_congr ⟨List.Perm.symm, List.Perm.symm⟩ Iff.rfl)

theorem bounded_iff (inputs : List Input) (outputs : List Output) (capacity : Nat) :
    AcceptsWithin table.program capacity (statement inputs outputs) ↔
      ∃ visits, table.realizes inputs outputs visits ∧
        ∀ tag, (visits.map table.tag).count tag ≤ capacity := by
  rw [table.presentation.flatten]
  apply exists_congr
  intro visits
  change (_ ∧ (∀ tag, (visits.map table.tag).count tag ≤ capacity) ∧
    (statement (Private := Private) inputs outputs).publicSend + ↑(visits.flatMap table.out) =
    (statement (Private := Private) inputs outputs).publicReceive + ↑(visits.flatMap table.inp)) ↔ _
  rw [split]
  unfold realizes
  exact ⟨fun valid => ⟨⟨valid.1, valid.2.2⟩, valid.2.1⟩,
    fun valid => ⟨valid.1.1, valid.2, valid.1.2⟩⟩

theorem accepts_iff (inputs : List Input) (outputs : List Output) :
    Accepts table.program (statement inputs outputs) ↔ table.accepts inputs outputs := by
  rw [accepts_iff_exists_bound]
  constructor
  · rintro ⟨capacity, accepted⟩
    obtain ⟨visits, valid, _⟩ := (table.bounded_iff _ _ _).mp accepted
    exact ⟨visits, valid⟩
  · rintro ⟨visits, valid⟩
    refine ⟨visits.length, (table.bounded_iff _ _ _).mpr ⟨visits, valid, ?_⟩⟩
    intro tag
    simpa using List.count_le_length (a := tag) (l := visits.map table.tag)

end ZkEvm.Lowering.Network

namespace ZkEvm.Lowering
open RCSModel.AbstractPermCS

variable {Input Result State Request Private ServicePrivate : Type}
  {Reply : Request → Type} {function : FunctionIR Reply Input Result}

theorem pure_rcs_iff {pureFunction : Input → Result}
    (implementation : PureWitness pureFunction Private) (argument : Input) (result : Result) :
    Accepts implementation.table.program (Network.statement [(argument, result)] []) ↔
      result = pureFunction argument :=
  (implementation.table.accepts_iff _ _).trans (pure_iff implementation argument result)

variable (implementation : FunctionWitness function State Private)
  (handler : Script.Handler Reply State) (service : Resource (interaction handler) ServicePrivate)

theorem compile_rcs_iff (claim : Judgment Input Result State) :
    Accepts ((implementation.lower handler).link service).program
      (Network.statement [claim] []) ↔
    ∃ history, Script.run handler claim.initial (function claim.argument) =
      some (claim.result, claim.finalState, history) :=
  (Network.accepts_iff _ _ _).trans (implementation.compile_iff handler service claim)

theorem compile_rcs_deterministic {argument : Input} {initial firstFinal secondFinal : State}
    {firstResult secondResult : Result}
    (first : Accepts ((implementation.lower handler).link service).program
      (Network.statement [⟨argument, firstResult, initial, firstFinal⟩] []))
    (second : Accepts ((implementation.lower handler).link service).program
      (Network.statement [⟨argument, secondResult, initial, secondFinal⟩] [])) :
    firstResult = secondResult ∧ firstFinal = secondFinal :=
  implementation.deterministic handler service ((Network.accepts_iff _ _ _).mp first)
    ((Network.accepts_iff _ _ _).mp second)

/-- Separate honest budgets suffice for the upstream per-component capacity. -/
theorem compile_rcs_budget {claim : Judgment Input Result State}
    {messages : List (Packet Reply State)} {frontBudget serviceBudget : Nat}
    (front : implementation.table.Fits [claim] messages frontBudget)
    (back : service.table.Fits messages [] serviceBudget) :
    AcceptsWithin ((implementation.lower handler).link service).program
      (frontBudget + serviceBudget) (Network.statement [claim] []) := by
  obtain ⟨visits, valid, bound⟩ := Network.link_budget _ _ front back
  refine (Network.bounded_iff _ _ _ _).mpr ⟨visits, valid, ?_⟩
  intro tag
  refine Nat.le_trans (List.count_le_length (a := tag)) ?_
  exact le_trans (le_of_eq (List.length_map (f := ((implementation.lower handler).link service).tag) (as := visits))) bound

end ZkEvm.Lowering

namespace ZkEvm.Lowering.Ownership
open RCSModel.AbstractPermCS

/-- Placement preserves relational composition for the upstream program. -/
theorem placed_rcs_iff {Input Output Wire Left Right Flag : Type} {size : Nat}
    {client : Network Input Wire Left} {service : Network Wire Output Right}
    (front : Ownership client Flag size) (back : Ownership service Flag size)
    (connection : front.Connection back) (inputs : List Input) (outputs : List Output) :
    Accepts ((client.link service).place (front.link back connection).layout).program
      (Network.statement inputs outputs) ↔
      ∃ messages, client.accepts inputs messages ∧ service.accepts messages outputs :=
  (Network.accepts_iff _ _ _).trans (front.link_iff back connection inputs outputs)

end ZkEvm.Lowering.Ownership

namespace ZkEvm.Lowering
open RCSModel.AbstractPermCS

/-- The compiled private alphabet has no intermediate resource messages. -/
theorem Inline.rcs_iff {Input Message Token Private : Type} {protocol : Protocol Message}
    (rule : Inline Message Token) (correct : rule.Correct protocol)
    (client : IR4 Input protocol Private) (widths : rule.Layout client.table) (claim : Input) :
    Accepts (rule.compile client.table widths).program (Network.statement [claim] []) ↔
      client.accepts claim :=
  (Network.accepts_iff _ _ _).trans (rule.compile_iff correct client widths claim)

/-- The memory layout only needs the number of accesses/declarations per
tag. Each one adds one receive port and replaces its original send port. -/
theorem InlineMemory.rcs_iff {Input Key Value Private : Type} [DecidableEq Key]
    (boundary : InlineMemory.Boundary Key Value)
    (client : IR4 Input (InlineMemory.protocol boundary) Private)
    (arity : Fin client.table.count → Nat)
    (fixed : ∀ visit, client.table.valid visit →
      (client.table.ports visit).produce.length = arity (client.table.tag visit)) (claim : Input) :
    Accepts ((InlineMemory.rule boundary).compile client.table
      (InlineMemory.layout boundary client.table arity fixed)).program
      (Network.statement [claim] []) ↔ client.accepts claim :=
  (InlineMemory.rule boundary).rcs_iff (InlineMemory.correct boundary) client _ claim

end ZkEvm.Lowering
