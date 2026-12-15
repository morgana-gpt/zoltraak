import ZkEvm.Lowering.Protocol

/-! Replace each logical output inside its producer. The output itself
never appears on the compiled permutation. Auxiliary visits may share
the replacement tokens, but cannot access the producer's private channels. -/
set_option autoImplicit false
namespace ZkEvm.Lowering

structure Inline (Message Token : Type) where
  Site : Type
  message : Site → Message
  check : Site → Prop
  send : Site → List Token
  receive : Site → List Token
  Auxiliary : Type
  count : Nat
  tag : Auxiliary → Fin count
  sends : Fin count → Nat
  receives : Fin count → Nat
  auxiliaryCheck : Auxiliary → Prop
  auxiliaryPorts : Auxiliary → Tagged.Bags Token

namespace Inline
variable {Input Message Token Private : Type} (rule : Inline Message Token)

def auxiliaryValid (visit : rule.Auxiliary) : Prop :=
  rule.auxiliaryCheck visit ∧
  (rule.auxiliaryPorts visit).send.length = rule.sends (rule.tag visit) ∧
  (rule.auxiliaryPorts visit).receive.length = rule.receives (rule.tag visit)

def balanced (sites : List rule.Site) (helpers : List rule.Auxiliary) : Prop :=
  (sites.flatMap rule.send ++ helpers.flatMap fun visit => (rule.auxiliaryPorts visit).send).Perm
    (sites.flatMap rule.receive ++ helpers.flatMap fun visit => (rule.auxiliaryPorts visit).receive)

def supports (messages : List Message) : Prop :=
  ∃ sites helpers, sites.map rule.message = messages ∧
    (∀ site ∈ sites, rule.check site) ∧ (∀ visit ∈ helpers, rule.auxiliaryValid visit) ∧
    rule.balanced sites helpers

/-- The protocol may constrain numbering. The producer's visit order is arbitrary. -/
def Correct (protocol : Protocol Message) : Prop :=
  ∀ messages ordered, protocol.domain messages → ordered.Perm messages →
    (rule.supports ordered ↔ protocol.accepts messages)

variable (client : Network Input Message Private)

abbrev Row := client.Visit × List rule.Site

def matchesRow (row : rule.Row client) : Prop :=
  client.valid row.1 ∧ row.2.map rule.message = (client.ports row.1).produce ∧
    ∀ site ∈ row.2, rule.check site

/-- A layout proves fixed arity for each original tag, including the private
ports already present on that component. -/
structure Layout where
  sends : Fin client.count → Nat
  receives : Fin client.count → Nat
  fits : ∀ row, rule.matchesRow client row →
    (client.ports row.1).send.length + (row.2.flatMap rule.send).length = sends (client.tag row.1) ∧
    (client.ports row.1).consume.length + ((client.ports row.1).receive.length +
      (row.2.flatMap rule.receive).length) = receives (client.tag row.1)

variable (layout : rule.Layout client)

abbrev compile : Network Input Empty (Private ⊕ Token) where
  count := client.count + rule.count
  Visit := rule.Row client ⊕ rule.Auxiliary
  tag := Sum.elim (fun row => Fin.castAdd rule.count (client.tag row.1))
    (fun visit => Fin.natAdd client.count (rule.tag visit))
  sends := Fin.addCases layout.sends rule.sends
  receives := Fin.addCases layout.receives rule.receives
  check := Sum.elim (rule.matchesRow client) rule.auxiliaryCheck
  ports visit := match visit with
    | .inl row =>
      let old := client.ports row.1
      {consume := old.consume
       send := Tagged.tag old.send (row.2.flatMap rule.send)
       receive := Tagged.tag old.receive (row.2.flatMap rule.receive)}
    | .inr helper =>
      {send := (rule.auxiliaryPorts helper).send.map Sum.inr
       receive := (rule.auxiliaryPorts helper).receive.map Sum.inr}

private theorem frontValid (row : rule.Row client) :
    (rule.compile client layout).valid (.inl row) ↔ rule.matchesRow client row := by
  simp only [Network.valid, Sum.elim_inl, Fin.addCases_left, Tagged.tag,
    List.length_append, List.length_map, List.length_nil, Nat.zero_add]
  exact ⟨And.left, fun valid => ⟨valid, layout.fits row valid⟩⟩

private theorem backValid (helper : rule.Auxiliary) :
    (rule.compile client layout).valid (.inr helper) ↔ rule.auxiliaryValid helper := by
  simp [Network.valid, auxiliaryValid]

private theorem groupBalance {Item : Type} (rows : List Item) (helpers : List rule.Auxiliary)
    (old : Item → List Private) (added : Item → List Token)
    (extra : rule.Auxiliary → List Token) :
    ((rows.flatMap fun row => Tagged.tag (old row) (added row)) ++
      helpers.flatMap fun helper => (extra helper).map (Sum.inr (α := Private))).Perm
      (Tagged.tag (rows.flatMap old) (rows.flatMap added ++ helpers.flatMap extra)) := by
  simpa only [Tagged.tag, List.map_append, List.append_assoc, List.map_flatMap] using
    (Network.gather rows old added).append_right
      (helpers.flatMap fun helper => (extra helper).map (Sum.inr (α := Private)))

private theorem grouped (inputs : List Input) (rows : List (rule.Row client))
    (helpers : List rule.Auxiliary) :
    (rule.compile client layout).realizes inputs [] (Tagged.tag rows helpers) ↔
    (∀ row ∈ rows, rule.matchesRow client row) ∧
    (∀ visit ∈ helpers, rule.auxiliaryValid visit) ∧
    (rows.flatMap fun row => (client.ports row.1).consume).Perm inputs ∧
    (rows.flatMap fun row => (client.ports row.1).send).Perm
      (rows.flatMap fun row => (client.ports row.1).receive) ∧
    rule.balanced (rows.flatMap Prod.snd) helpers := by
  have split := Network.moveBalance
    (rule.groupBalance rows helpers (fun row => (client.ports row.1).send)
      (fun row => row.2.flatMap rule.send) (fun visit => (rule.auxiliaryPorts visit).send))
    (rule.groupBalance rows helpers (fun row => (client.ports row.1).receive)
      (fun row => row.2.flatMap rule.receive) (fun visit => (rule.auxiliaryPorts visit).receive))
  rw [Network.tagBalance] at split
  have emptyMap {Source Target : Type} (visits : List Source) :
      (visits.flatMap fun _ => ([] : List Target)) = [] := by
    induction visits <;> simp_all only [List.flatMap_cons, List.flatMap_nil, List.nil_append]
  unfold Network.realizes
  simp only [Tagged.tag, List.forall_mem_append, List.forall_mem_map, frontValid, backValid,
    List.flatMap_append, List.flatMap_map, emptyMap, List.append_nil, List.Perm.refl,
    true_and, and_assoc, balanced, List.flatMap_assoc]
  exact and_congr_right fun _ => and_congr_right fun _ => and_congr_right fun _ => split

private theorem attach (visits : List client.Visit) (sites : List rule.Site)
    (enabled : ∀ visit ∈ visits, client.valid visit)
    (checked : ∀ site ∈ sites, rule.check site)
    (order : sites.map rule.message = visits.flatMap fun visit => (client.ports visit).produce) :
    ∃ rows : List (rule.Row client), rows.map Prod.fst = visits ∧ rows.flatMap Prod.snd = sites ∧
      ∀ row ∈ rows, rule.matchesRow client row := by
  induction visits generalizing sites with
  | nil =>
    simp at order
    subst sites
    exact ⟨[], rfl, rfl, by simp⟩
  | cons visit visits smaller =>
    rw [List.flatMap_cons] at order
    obtain ⟨head, tail, rfl, headOrder, tailOrder⟩ := List.map_eq_append_iff.mp order
    rw [List.forall_mem_append] at checked
    rw [List.forall_mem_cons] at enabled
    obtain ⟨rows, original, added, valid⟩ := smaller tail enabled.2 checked.2 tailOrder
    refine ⟨(visit, head) :: rows, by simp [original], by simp [added], ?_⟩
    exact List.forall_mem_cons.mpr ⟨⟨enabled.1, headOrder, checked.1⟩, valid⟩

def outputs (visits : List client.Visit) :=
  visits.flatMap fun visit => (client.ports visit).produce

/-- Exactly the original visits plus the auxiliary visits. The sites are
local witnesses, not components or intermediate permutation messages. -/
theorem realizes_iff (inputs : List Input) (visits : List client.Visit)
    (helpers : List rule.Auxiliary) :
    (∃ rows : List (rule.Row client), rows.map Prod.fst = visits ∧
      (rule.compile client layout).realizes inputs [] (Tagged.tag rows helpers)) ↔
    client.realizes inputs (outputs client visits) visits ∧
    ∃ sites, sites.map rule.message = outputs client visits ∧
      (∀ site ∈ sites, rule.check site) ∧ (∀ visit ∈ helpers, rule.auxiliaryValid visit) ∧
      rule.balanced sites helpers := by
  constructor
  · rintro ⟨rows, rfl, accepted⟩
    obtain ⟨enabled, extra, consumed, old, added⟩ := (rule.grouped client layout ..).mp accepted
    refine ⟨⟨?_, by simpa only [List.flatMap_map] using consumed, .refl _,
      by simpa only [List.flatMap_map] using old⟩, rows.flatMap Prod.snd, ?_, ?_, extra, added⟩
    · rw [List.forall_mem_map]
      exact fun row member => (enabled row member).1
    · unfold outputs
      rw [List.flatMap_map, List.map_flatMap]
      simp only [List.flatMap_def]
      exact congrArg List.flatten (List.map_inj_left.mpr fun row member => (enabled row member).2.1)
    · rw [List.forall_mem_flatMap]
      exact fun row member => (enabled row member).2.2
  · rintro ⟨⟨enabled, consumed, _, old⟩, sites, order, checked, extra, added⟩
    obtain ⟨rows, rfl, rfl, localChecks⟩ := rule.attach client visits sites enabled checked order
    simp only [List.flatMap_map] at consumed old
    exact ⟨rows, rfl, (rule.grouped client layout ..).mpr ⟨localChecks, extra, consumed, old, added⟩⟩

theorem accepts_iff (inputs : List Input) :
    (rule.compile client layout).accepts inputs [] ↔
      ∃ visits, client.realizes inputs (outputs client visits) visits ∧
        rule.supports (outputs client visits) := by
  constructor
  · rintro ⟨mixed, valid⟩
    have groupedRun := ((rule.compile client layout).reorder (Network.partition mixed)).mp valid
    obtain ⟨accepted, sites, proofs⟩ := (rule.realizes_iff client layout inputs
      ((mixed.filterMap Sum.getLeft?).map Prod.fst) (mixed.filterMap Sum.getRight?)).mp
      ⟨_, rfl, groupedRun⟩
    exact ⟨_, accepted, sites, _, proofs⟩
  · rintro ⟨visits, accepted, sites, helpers, proofs⟩
    obtain ⟨rows, _, valid⟩ := (rule.realizes_iff client layout inputs visits helpers).mpr
      ⟨accepted, sites, proofs⟩
    exact ⟨_, valid⟩

theorem compile_iff {protocol : Protocol Message} (correct : rule.Correct protocol)
    (program : IR4 Input protocol Private) (widths : rule.Layout program.table) (claim : Input) :
    (rule.compile program.table widths).accepts [claim] [] ↔ program.accepts claim := by
  rw [rule.accepts_iff]
  constructor
  · rintro ⟨visits, valid, supported⟩
    have accepted : program.table.accepts [claim] (outputs program.table visits) := ⟨_, valid⟩
    exact ⟨_, accepted, (correct _ _ (program.shape claim _ accepted) (.refl _)).mp supported⟩
  · rintro ⟨messages, accepted, verified⟩
    have domain := program.shape claim messages accepted
    obtain ⟨visits, enabled, consumed, produced, balanced⟩ := accepted
    exact ⟨visits, ⟨enabled, consumed, .refl _, balanced⟩, (correct _ _ domain produced).mpr verified⟩

private theorem liftOrder {Site : Type} (message : Site → Message)
    {source target : List Message} (order : source.Perm target)
    {sites : List Site} (equal : sites.map message = source) :
    ∃ other, sites.Perm other ∧ other.map message = target := by
  induction order generalizing sites with
  | nil => exact ⟨_, .refl _, equal⟩
  | cons head _ smaller =>
    cases sites with
    | nil => contradiction
    | cons site rest =>
      obtain ⟨first, tail⟩ := List.cons.inj equal
      obtain ⟨other, perm, mapped⟩ := smaller tail
      exact ⟨_, perm.cons site, by simp [first, mapped]⟩
  | swap =>
    rcases sites with _ | ⟨first, _ | ⟨second, rest⟩⟩
    · contradiction
    · simp at equal
    · simp at equal
      exact ⟨_, .swap second first rest, by simp [equal]⟩
  | trans _ _ left right =>
    obtain ⟨middle, one, mapped⟩ := left equal
    obtain ⟨finalSites, two, last⟩ := right mapped
    exact ⟨_, one.trans two, last⟩

theorem reorder {first second : List Message} (order : first.Perm second)
    (supported : rule.supports first) : rule.supports second := by
  obtain ⟨sites, helpers, equal, checks, valid, balanced⟩ := supported
  obtain ⟨other, perm, mapped⟩ := liftOrder rule.message order equal
  refine ⟨other, helpers, mapped, fun site member => checks site (perm.mem_iff.mpr member), valid, ?_⟩
  exact ((perm.flatMap_right rule.send).append_right _).symm.trans
    (balanced.trans ((perm.flatMap_right rule.receive).append_right _))

end Inline
end ZkEvm.Lowering
