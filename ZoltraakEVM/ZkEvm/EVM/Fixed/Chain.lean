import ZkEvm.Lowering.Network

/-! A finite stream transducer with one public header and a bag of
public data packets. The anchor emits the scalar endpoints. Each step
may consume one data packet and may emit two declaration packets.
The only private wire is a numbered control state. -/
set_option autoImplicit false
namespace ZkEvm.Lowering

structure Chain (Header Input Output Control Event : Type) where
  boundary : Header → Control → Control → Output → Prop
  step : Step Control Event
  consume : Event → List Input
  produce : Event → List Output
  inputBound : ∀ event, (consume event).length ≤ 1
  outputBound : ∀ event, (produce event).length ≤ 2

namespace Chain
variable {Header Input Output Control Event : Type}
  (spec : Chain Header Input Output Control Event)

structure Anchor where
  header : Header
  first : Control
  last : Nat × Control
  endpoint : Output
  valid : spec.boundary header first last.2 endpoint

structure Row where
  source : Nat × Control
  next : Control
  event : Event
  valid : spec.step source.2 event next

def target (row : Row spec) := (row.source.1 + 1, row.next)

def sends (tag : Fin 6) := tag.val / 2 + 1
def receives (tag : Fin 6) := tag.val % 2 + 1

def shape (event : Event) : Fin 6 :=
  ⟨2 * (spec.produce event).length + (spec.consume event).length, by
    have := spec.outputBound event
    have := spec.inputBound event
    omega⟩

abbrev table : Network (Header ⊕ Input) Output (Nat × Control) where
  count := 7
  Visit := Anchor spec ⊕ Row spec
  tag := Sum.elim (fun _ => 0) (fun row => (shape spec row.event).succ)
  sends := Fin.cases 2 sends
  receives := Fin.cases 2 receives
  check _ := True
  ports
    | .inl anchor => {consume := [.inl anchor.header], produce := [anchor.endpoint],
                      send := [(0, anchor.first)], receive := [anchor.last]}
    | .inr row => {consume := (spec.consume row.event).map Sum.inr, produce := spec.produce row.event,
                   send := [target spec row], receive := [row.source]}

theorem valid (visit : (table spec).Visit) : (table spec).valid visit := by
  rcases visit with anchor | row
  · exact ⟨trivial, rfl, rfl⟩
  · have := spec.inputBound row.event
    simp [Network.valid, shape, sends, receives]
    omega

def balance (start finish : Nat × Control) (rows : List (Row spec)) :=
  (start :: rows.map (target spec)).Perm (finish :: rows.map Row.source)

private theorem noCycles {rows : List (Row spec)}
    (balanced : (rows.map (target spec)).Perm (rows.map Row.source)) : rows = [] := by
  have absent : ∀ bound : Nat, ∀ row ∈ rows, row.source.1 < bound → False := by
    intro bound
    induction bound with
    | zero => intros; omega
    | succ bound smaller =>
      intro row present below
      obtain ⟨prior, member, equal⟩ := List.mem_map.mp
        (balanced.mem_iff.mpr (List.mem_map.mpr ⟨row, present, rfl⟩))
      have index : prior.source.1 + 1 = row.source.1 := congrArg Prod.fst equal
      exact smaller prior member (by omega)
  cases rows with
  | nil => rfl
  | cons row rest => exact (absent (row.source.1 + 1) row (by simp) (by omega)).elim

private theorem follow (rows : List (Row spec)) (start finish : Nat × Control)
    (balanced : balance spec start finish rows) :
    ∃ events, Run spec.step start.2 events finish.2 ∧ (rows.map Row.event).Perm events := by
  suffices aux : ∀ fuel : Nat, ∀ (rows : List (Row spec)) (start : Nat × Control),
      rows.length < fuel → balance spec start finish rows →
      ∃ events, Run spec.step start.2 events finish.2 ∧ (rows.map Row.event).Perm events from
    aux _ rows start (Nat.lt_succ_self _) balanced
  intro fuel
  induction fuel with
  | zero => intros; omega
  | succ fuel smaller =>
    intro rows start short chain
    rcases List.mem_cons.mp (chain.mem_iff.mp List.mem_cons_self) with equal | member
    · subst start
      obtain rfl := noCycles spec chain.cons_inv
      exact ⟨[], .nil _, .refl _⟩
    obtain ⟨row, present, rfl⟩ := List.mem_map.mp member
    obtain ⟨before, after, rfl⟩ := List.mem_iff_append.mp present
    have order : (before ++ row :: after).Perm (row :: (before ++ after)) := List.perm_middle
    have bound := order.length_eq
    rw [List.length_cons] at bound
    have moved := ((order.map (target spec)).symm.cons _).trans
      (chain.trans ((order.map Row.source).cons _))
    have tail := (moved.trans (List.Perm.swap _ _ _)).cons_inv
    obtain ⟨events, run, perm⟩ :=
      smaller (before ++ after) (target spec row) (by omega) tail
    exact ⟨_, .cons row.valid run, (order.map Row.event).trans (perm.cons _)⟩

private theorem build {start finish events} (run : Run spec.step start events finish) (index : Nat) :
    ∃ rows last, balance spec (index, start) (last, finish) rows ∧ rows.map Row.event = events := by
  induction run generalizing index with
  | nil => exact ⟨[], index, .refl _, rfl⟩
  | @cons start event next rest finish first _ shorter =>
    obtain ⟨rows, last, linked, rfl⟩ := shorter (index + 1)
    let row : Row spec := ⟨(index, start), next, event, first⟩
    exact ⟨row :: rows, last, (linked.cons _).trans (.swap _ _ _), rfl⟩

private theorem singles {A B : Type} (items : List A) (f : A → B) :
    (items.flatMap fun item => [f item]) = items.map f := by
  induction items <;> simp_all

private theorem grouped (header : Header) (inputs : List Input) (outputs : List Output)
    (anchors : List (Anchor spec)) (rows : List (Row spec)) :
    (table spec).realizes (Tagged.tag [header] inputs) outputs (Tagged.tag anchors rows) ↔
    ∃ anchor, anchors = [anchor] ∧ anchor.header = header ∧
      ((rows.map Row.event).flatMap spec.consume).Perm inputs ∧
      (anchor.endpoint :: (rows.map Row.event).flatMap spec.produce).Perm outputs ∧
      balance spec (0, anchor.first) anchor.last rows := by
  have input : ((Tagged.tag anchors rows).flatMap
      fun visit => ((table spec).ports visit).consume) =
      Tagged.tag (anchors.map Anchor.header) ((rows.map Row.event).flatMap spec.consume) := by
    simp [Tagged.tag, List.flatMap_map, singles, List.map_flatMap, Function.comp_def]
  unfold Network.realizes
  rw [input, Network.tagBalance, List.perm_singleton]
  constructor
  · rintro ⟨_, ⟨equal, order⟩, produced, linked⟩
    obtain ⟨anchor, rfl, rfl⟩ := List.map_eq_singleton_iff.mp equal
    refine ⟨anchor, rfl, rfl, order, ?_, ?_⟩
    · simpa [Tagged.tag, List.flatMap_map, Function.comp_def] using produced
    · simpa [Tagged.tag, List.flatMap_map, singles, balance, Function.comp_def] using linked
  · rintro ⟨anchor, rfl, rfl, order, produced, linked⟩
    refine ⟨fun v _ => valid spec v, ⟨rfl, order⟩, ?_, ?_⟩
    · simpa [Tagged.tag, List.flatMap_map, Function.comp_def] using produced
    · simpa [Tagged.tag, List.flatMap_map, singles, balance, Function.comp_def] using linked

def realizes (header : Header) (inputs : List Input) (outputs : List Output) : Prop :=
  ∃ first last endpoint events,
    spec.boundary header first last endpoint ∧ Run spec.step first events last ∧
    (events.flatMap spec.consume).Perm inputs ∧
    (endpoint :: events.flatMap spec.produce).Perm outputs

theorem correct (header : Header) (inputs : List Input) (outputs : List Output) :
    (table spec).accepts (Tagged.tag [header] inputs) outputs ↔ spec.realizes header inputs outputs := by
  constructor
  · rintro ⟨visits, realized⟩
    obtain ⟨anchor, _, same, consumed, produced, linked⟩ :=
      (grouped spec header inputs outputs _ _).mp
        (((table spec).reorder (Network.partition visits)).mp realized)
    obtain ⟨events, run, perm⟩ := follow spec _ _ _ linked
    subst header
    exact ⟨_, _, _, events, anchor.valid, run, (perm.symm.flatMap_right _).trans consumed,
      ((perm.symm.flatMap_right _).cons _).trans produced⟩
  · rintro ⟨first, last, endpoint, events, bound, run, consumed, produced⟩
    obtain ⟨rows, clock, linked, rfl⟩ := build spec run 0
    let anchor : Anchor spec := ⟨header, first, (clock, last), endpoint, bound⟩
    exact ⟨_, (grouped spec header inputs outputs [anchor] rows).mpr
      ⟨anchor, rfl, rfl, consumed, produced, linked⟩⟩

end Chain
end ZkEvm.Lowering
