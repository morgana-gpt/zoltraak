import ZkEvm.EVM.Endpoints
import ZkEvm.EVM.Backend.Compile

/-! Only the declaration consumes a public claim. Its two sets of boundary
tokens depend on the stores. Worker ports are independent of both stores. -/
set_option autoImplicit false
namespace ZkEvm.EVM.Backend
open Lowering Ports InlineMemory

structure Statement where
  input : Input
  result : Result
  finalState : Store

def Statement.control (claim : Statement) : Output × Output :=
  (.inl claim.input.entry, .inr claim.result)

variable (crypto : Primitives)

abbrev fixed (claim : Statement) :=
  compile crypto claim.input.store claim.finalState capacity

abbrev Wire := ScalarClient.Ticket Output ⊕ MemoryBus.Token Bank Payload

abbrev Visit := (ScalarClient.Claim Output × Nat × Nat ⊕
  ScalarClient.Work (machine crypto capacity) keys) × List (Site Bank Payload) ⊕ Empty

abbrev table : Network Statement Empty Wire where
  count := (capacity + 1 + 1) + 0
  Visit := Statement × Visit crypto
  tag visit := (fixed crypto visit.1).tag visit.2
  sends := Fin.addCases (m := capacity + 1 + 1) (n := 0) (Fin.cases (keys.length + 1) (fun width => width.val + 1)) Fin.elim0
  receives := Fin.addCases (m := capacity + 1 + 1) (n := 0) (fun tag =>
    Fin.cases 2 (fun _ => 1) tag + Fin.cases keys.length Fin.val tag) Fin.elim0
  ports visit :=
    let old := (fixed crypto visit.1).ports visit.2
    {consume := old.consume.map (fun _ => visit.1), produce := old.produce, send := old.send, receive := old.receive}
  check visit :=
    (fixed crypto visit.1).check visit.2 ∧
    ∀ control ∈ ((fixed crypto visit.1).ports visit.2).consume, control = visit.1.control

theorem valid (claim : Statement) (visit : Visit crypto) :
    (table crypto).valid (claim, visit) ↔
    (fixed crypto claim).valid visit ∧
    ∀ control ∈ ((fixed crypto claim).ports visit).consume, control = claim.control := by
  unfold Network.valid
  simp only [List.length_map]
  exact ⟨fun h => ⟨⟨h.1.1,h.2⟩,h.1.2⟩, fun h => ⟨⟨h.1.1,h.2⟩,h.1.2⟩⟩

private theorem transferLengths {I O W : Type} {p q : Lowering.Ports I O W} {s r : Nat}
    (same : p = q)
    (h : p.produce.length + p.send.length = s ∧ p.consume.length + p.receive.length = r) :
    q.produce.length + q.send.length = s ∧ q.consume.length + q.receive.length = r := same ▸ h

private theorem worker (first second : Statement) (visit : Visit crypto)
    (checked : (fixed crypto first).valid visit)
    (empty : ((fixed crypto first).ports visit).consume = []) :
    (fixed crypto second).valid visit ∧
      (fixed crypto first).ports visit = (fixed crypto second).ports visit := by
  rcases visit with ⟨bound | work, sites⟩ | impossible
  · contradiction
  · have order : sites.map message = ScalarClient.events (machine crypto capacity)
        (boundary first.input.store first.finalState) work := checked.1.2.1
    have right : ∀ site ∈ sites, ∃ row, site = Sum.inr row := by
      intro site member
      have occurs := List.mem_map_of_mem (f := message) member
      rw [order] at occurs
      obtain ⟨_, _, same⟩ := List.mem_map.mp occurs
      cases site with
      | inl => contradiction
      | inr => exact ⟨_, rfl⟩
    have ports : (fixed crypto first).ports (.inl (.inr work, sites)) =
        (fixed crypto second).ports (.inl (.inr work, sites)) := by
      clear checked empty order
      induction sites with
      | nil => rfl
      | cons site rest smaller =>
        obtain ⟨row, rfl⟩ := right site (by simp)
        specialize smaller (fun item mem => right item (by simp [mem]))
        simp [fixed, compile, ScalarClient.compile, Inline.compile, ScalarClient.table, rule,
          Tagged.tag, InlineMemory.send, InlineMemory.receive] at smaller ⊢
        exact smaller
    refine ⟨⟨checked.1, ?_⟩, ports⟩
    exact transferLengths ports checked.2
  · cases impossible


private theorem transport {A B W : Type} {source : Network A Empty W}
    {target : Network B Empty W} {claim : A} {result : B}
    {visits : List source.Visit} (accepted : source.realizes [claim] [] visits)
    (project : source.Visit → target.Visit)
    (preserves : ∀ visit ∈ visits, target.valid (project visit) ∧
      (target.ports (project visit)).consume = (source.ports visit).consume.map (fun _ => result) ∧
      (target.ports (project visit)).produce = (source.ports visit).produce ∧
      (target.ports (project visit)).send = (source.ports visit).send ∧
      (target.ports (project visit)).receive = (source.ports visit).receive) :
    target.accepts [result] [] := by
  refine ⟨visits.map project, ?_, ?_, ?_, ?_⟩
  · intro item member
    obtain ⟨visit, mem, rfl⟩ := List.mem_map.mp member
    exact (preserves visit mem).1
  · have same := accepted.2.1.map (fun _ => result)
    rw [List.map_flatMap] at same
    rw [List.flatMap_map, List.flatMap_def, List.map_congr_left (fun v h => (preserves v h).2.1)]
    exact same
  · rw [List.flatMap_map, List.flatMap_def, List.map_congr_left (fun v h => (preserves v h).2.2.1)]
    exact accepted.2.2.1
  · rw [List.flatMap_map, List.flatMap_map, List.flatMap_def, List.flatMap_def,
        List.map_congr_left (fun v h => (preserves v h).2.2.2.1),
        List.map_congr_left (fun v h => (preserves v h).2.2.2.2)]
    exact accepted.2.2.2

private theorem sole {A W : Type} {source : Network A Empty W}
    {claim : A} {visits : List source.Visit} (accepted : source.realizes [claim] [] visits)
    {visit : source.Visit} (mem : visit ∈ visits) :
    ∀ item ∈ (source.ports visit).consume, item = claim := by
  intro item occurs
  exact List.mem_singleton.mp (accepted.2.1.mem_iff.mp (List.mem_flatMap.mpr ⟨visit, mem, occurs⟩))


theorem table_iff (claim : Statement) :
    (table crypto).accepts [claim] [] ↔
      ∃ fuel, run crypto fuel claim.input = some (claim.result, claim.finalState) := by
  rw [← compile_iff]
  constructor
  · rintro ⟨visits, accepted⟩
    refine transport (target := fixed crypto claim) accepted Prod.snd ?_
    rintro ⟨other, visit⟩ member
    obtain ⟨checked, agrees⟩ := (valid crypto other visit).mp (accepted.1 _ member)
    by_cases equal : other = claim
    · subst other
      refine ⟨checked, ?_, rfl, rfl, rfl⟩
      change ((fixed crypto claim).ports visit).consume =
        (((fixed crypto claim).ports visit).consume.map _).map _
      rw [List.map_map]
      exact (List.map_id _).symm.trans (List.map_congr_left (fun v h => agrees v h))
    · have empty : ((fixed crypto other).ports visit).consume = [] := by
        apply List.eq_nil_iff_forall_not_mem.mpr
        intro item occurs
        exact equal (sole accepted member other (List.mem_map.mpr ⟨item, occurs, rfl⟩))
      obtain ⟨validWork, same⟩ := worker crypto other claim visit checked empty
      refine ⟨validWork, ?_, congrArg Lowering.Ports.produce same.symm,
        congrArg Lowering.Ports.send same.symm, congrArg Lowering.Ports.receive same.symm⟩
      change ((fixed crypto claim).ports visit).consume =
        (((fixed crypto other).ports visit).consume.map _).map _
      rw [← same, empty]
      rfl
  · rintro ⟨visits, accepted⟩
    exact transport (source := fixed crypto claim) (target := table crypto) accepted
      (fun v => (claim, v)) fun visit member =>
        ⟨(valid crypto claim visit).mpr ⟨accepted.1 _ member, sole accepted member⟩,
          rfl, rfl, rfl, rfl⟩


section Public
variable {A B W : Type} (source : Network A Empty W) (expose : A → B → Prop)

/-- Hide the unique consumed input behind an opening proof. -/
abbrev publicTable : Network B Empty W where
  count := source.count
  Visit := B × source.Visit
  tag visit := source.tag visit.2
  sends := source.sends
  receives := source.receives
  ports visit :=
    let old := source.ports visit.2
    {consume := old.consume.map (fun _ => visit.1), produce := old.produce,
      send := old.send, receive := old.receive}
  check visit := source.check visit.2 ∧ ∀ raw ∈ (source.ports visit.2).consume, expose raw visit.1

private theorem publicValid (publicInput : B) (visit : source.Visit) :
    (publicTable source expose).valid (publicInput, visit) ↔ source.valid visit ∧
      ∀ raw ∈ (source.ports visit).consume, expose raw publicInput := by
  simp only [Network.valid, List.length_map]
  exact ⟨fun h => ⟨⟨h.1.1,h.2⟩,h.1.2⟩, fun h => ⟨⟨h.1.1,h.2⟩,h.1.2⟩⟩

theorem public_iff (claim : B) :
    (publicTable source expose).accepts [claim] [] ↔
      ∃ raw, expose raw claim ∧ source.accepts [raw] [] := by
  constructor
  · rintro ⟨visits, accepted⟩
    have one : (visits.flatMap fun visit => (source.ports visit.2).consume).length = 1 := by
      have size := accepted.2.1.length_eq
      simp only [publicTable, List.length_flatMap,
        List.length_map, List.length_cons, List.length_nil] at size ⊢
      exact size
    obtain ⟨raw, unique⟩ := List.length_eq_one_iff.mp one
    have occurs : raw ∈ visits.flatMap (fun visit => (source.ports visit.2).consume) := by
      rw [unique]; simp
    obtain ⟨⟨name, visit⟩, member, found⟩ := List.mem_flatMap.mp occurs
    have same : name = claim := sole accepted member name (List.mem_map.mpr ⟨raw, found, rfl⟩)
    subst name
    refine ⟨raw, ((publicValid source expose claim visit).mp
      (accepted.1 _ member)).2 raw found, transport accepted Prod.snd ?_⟩
    rintro ⟨name, visit⟩ member
    refine ⟨((publicValid source expose name visit).mp (accepted.1 _ member)).1, ?_, rfl, rfl, rfl⟩
    change (source.ports visit).consume = ((source.ports visit).consume.map _).map _
    rw [List.map_map]
    refine (List.map_id _).symm.trans (List.map_congr_left ?_)
    intro item mem
    have inside : item ∈ visits.flatMap (fun visit => (source.ports visit.2).consume) :=
      List.mem_flatMap.mpr ⟨_, member, mem⟩
    rw [unique] at inside
    exact List.mem_singleton.mp inside
  · rintro ⟨raw, opened, visits, accepted⟩
    refine transport accepted (fun visit => (claim, visit)) ?_
    intro visit mem
    refine ⟨(publicValid source expose claim visit).mpr ⟨accepted.1 _ mem, ?_⟩, rfl, rfl, rfl, rfl⟩
    intro item occurs
    rw [sole accepted mem item occurs]
    exact opened

end Public

variable {crypto : Primitives} (scheme : Endpoints crypto)

def opening (raw : Statement) (claim : Endpoints.Claim) : Prop :=
  ∃ evidence, scheme.opens claim.initial evidence raw.input ∧ raw.input.entry = claim.argument ∧
    scheme.output raw.finalState = claim.finalState ∧ raw.result = claim.result

abbrev authenticated := publicTable (table crypto) (opening scheme)

theorem authenticated_iff (claim : Endpoints.Claim) :
    (authenticated scheme).accepts [claim] [] ↔ scheme.accepts claim := by
  rw [authenticated, public_iff, scheme.accepts_iff]
  simp only [table_iff, ← EVM.accepts_iff]
  constructor
  · rintro ⟨⟨input, result, last⟩, ⟨proof, opened, entry, digest, same⟩, ran⟩
    change result = claim.result at same
    subst result
    exact ⟨proof, input, last, opened, entry, digest, ran⟩
  · rintro ⟨proof, input, last, opened, entry, digest, ran⟩
    exact ⟨⟨input, claim.result, last⟩, ⟨proof, opened, entry, digest, rfl⟩, ran⟩

end ZkEvm.EVM.Backend
