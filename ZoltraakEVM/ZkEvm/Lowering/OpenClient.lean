import ZkEvm.Lowering.ScalarClient
import ZkEvm.Lowering.PublicMemory

/-! A uniform scalar table. Its statement supplies the control endpoints
and one public packet per key. The program is independent of those keys. -/
set_option autoImplicit false
namespace ZkEvm.Lowering.OpenClient
open PublicMemory
open ScalarClient (Machine Ticket)
variable {Control Key Value : Type} (machine : Machine Control Key Value)

structure Work where
  source : Ticket Control
  next : Control
  tag : Fin machine.count
  ops : List (KV.Op Key Value)
  fits : ops.length = machine.width tag
  valid : machine.localStep tag source.2.2 ops next

def target (row : Work machine) : Ticket Control :=
  (row.source.1 + 1, row.source.2.1 + row.ops.length, row.next)

def events (row : Work machine) : List (Message Key Value) :=
  (row.ops.zipIdx row.source.2.1).map Sum.inr

def balance (start finish : Ticket Control) (rows : List (Work machine)) :=
  (start :: rows.map (target machine)).Perm (finish :: rows.map Work.source)

def step : Step Control (List (KV.Op Key Value)) := fun before ops after =>
  ∃ tag, ops.length = machine.width tag ∧ machine.localStep tag before ops after

def numbered (ops : List (KV.Op Key Value)) (clock : Nat) : List (Message Key Value) :=
  (ops.zipIdx clock).map Sum.inr

private theorem noCycles {rows : List (Work machine)}
    (balanced : (rows.map (target machine)).Perm (rows.map Work.source)) : rows = [] := by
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

private theorem follow (rows : List (Work machine)) (start finish : Ticket Control)
    (balanced : balance machine start finish rows) :
    ∃ blocks, Run (step machine) start.2.2 blocks finish.2.2 ∧
      (rows.flatMap (events machine)).Perm (numbered blocks.flatten start.2.1) := by
  suffices aux : ∀ fuel : Nat, ∀ (rows : List (Work machine)) (start : Ticket Control),
      rows.length < fuel → balance machine start finish rows →
      ∃ blocks, Run (step machine) start.2.2 blocks finish.2.2 ∧
        (rows.flatMap (events machine)).Perm (numbered blocks.flatten start.2.1) from
    aux _ rows start (Nat.lt_succ_self _) balanced
  intro fuel
  induction fuel with
  | zero => intros; omega
  | succ fuel smaller =>
    intro rows start short chain
    rcases List.mem_cons.mp (chain.mem_iff.mp List.mem_cons_self) with equal | member
    · subst start
      obtain rfl := noCycles machine chain.cons_inv
      exact ⟨[], .nil _, .refl _⟩
    obtain ⟨row, present, rfl⟩ := List.mem_map.mp member
    obtain ⟨before, after, rfl⟩ := List.mem_iff_append.mp present
    have order : (before ++ row :: after).Perm (row :: (before ++ after)) := List.perm_middle
    have bound := order.length_eq
    rw [List.length_cons] at bound
    have moved := ((order.map (target machine)).symm.cons row.source).trans
      (chain.trans ((order.map Work.source).cons _))
    have tail := (moved.trans (List.Perm.swap _ _ _)).cons_inv
    obtain ⟨blocks, run, packets⟩ :=
      smaller (before ++ after) (target machine row) (by omega) tail
    refine ⟨row.ops :: blocks, .cons ⟨row.tag, row.fits, row.valid⟩ run,
      (order.flatMap_right _).trans ?_⟩
    simp only [numbered, List.flatten_cons, List.zipIdx_append, List.map_append, List.flatMap_cons]
    exact packets.append_left _

private theorem build {start finish blocks}
    (run : Run (step machine) start blocks finish) (index clock : Nat) :
    ∃ rows last endClock,
      balance machine (index, clock, start) (last, endClock, finish) rows ∧
      rows.flatMap (events machine) = numbered blocks.flatten clock := by
  induction run generalizing index clock with
  | nil => exact ⟨[], index, clock, .refl _, rfl⟩
  | @cons start ops next rest finish first _ shorter =>
    obtain ⟨tag, fits, valid⟩ := first
    obtain ⟨rows, last, endClock, linked, packets⟩ := shorter (index + 1) (clock + ops.length)
    let row : Work machine := ⟨(index, clock, start), next, tag, ops, fits, valid⟩
    refine ⟨row :: rows, last, endClock, (linked.cons _).trans (.swap _ _ _), ?_⟩
    simp only [List.flatMap_cons, packets, numbered, List.flatten_cons, List.zipIdx_append, List.map_append]
    rfl

abbrev Input (Control Key Value : Type) := Declaration Key Value ⊕ ScalarClient.Claim Control
abbrev Anchor (Control : Type) := ScalarClient.Claim Control × Nat × Nat

abbrev table : Network (Input Control Key Value) (Message Key Value) (Ticket Control) where
  Visit := Declaration Key Value ⊕ Anchor Control ⊕ Work machine
  count := machine.count + 2
  tag := Sum.elim (fun _ => 0) (Sum.elim (fun _ => 1) (fun row => row.tag.succ.succ))
  sends := Fin.cases 1 (Fin.cases 1 (fun tag => machine.width tag + 1))
  receives := Fin.cases 1 (Fin.cases 2 (fun _ => 1))
  check _ := True
  ports
    | .inl decl => {consume := [.inl decl], produce := [.inl decl]}
    | .inr (.inl (claim, last, clock)) =>
      {consume := [.inr claim], send := [(0, 1, claim.1)], receive := [(last, clock, claim.2)]}
    | .inr (.inr row) =>
      {produce := events machine row, send := [target machine row], receive := [row.source]}

def arity : Fin (machine.count + 2) → Nat := Fin.cases 1 (Fin.cases 0 machine.width)

theorem fixed (visit : (table machine).Visit) (_valid : (table machine).valid visit) :
    ((table machine).ports visit).produce.length = arity machine ((table machine).tag visit) := by
  rcases visit with decl | bound | row
  · rfl
  · rfl
  · simp [arity, events, row.fits]

private theorem singles {Source Target : Type} (items : List Source) (value : Source → Target) :
    (items.flatMap fun item => [value item]) = items.map value := by
  induction items <;> simp_all

private theorem tagged {A B : Type} (a c : List A) (b d : List B) :
    (Tagged.tag a b).Perm (Tagged.tag c d) ↔ a.Perm c ∧ b.Perm d :=
  Tagged.merge_iff ⟨a,c⟩ ⟨b,d⟩

private theorem grouped (claim : ScalarClient.Claim Control) (declared seen : List (Declaration Key Value))
    (messages : List (Message Key Value)) (bounds : List (Anchor Control))
    (rows : List (Work machine)) :
    (table machine).realizes (Tagged.tag declared [claim]) messages
      (Tagged.tag seen (Tagged.tag bounds rows)) ↔
    ∃ last clock, bounds = [(claim, last, clock)] ∧ seen.Perm declared ∧
      (seen.map Sum.inl ++ rows.flatMap (events machine)).Perm messages ∧
      balance machine (0, 1, claim.1) (last, clock, claim.2) rows := by
  have valid : ∀ visit, (table machine).valid visit := by
    rintro (decl | bound | row)
    · exact ⟨trivial, rfl, rfl⟩
    · exact ⟨trivial, rfl, rfl⟩
    · simp [Network.valid, events, row.fits]
  have input : ((Tagged.tag seen (Tagged.tag bounds rows)).flatMap
      fun visit => ((table machine).ports visit).consume) =
      Tagged.tag seen (bounds.map Prod.fst) := by
    simp [Tagged.tag, List.flatMap_map, singles, Function.comp_def]
  have empty : (seen.flatMap fun _ => ([] : List (Ticket Control))) = [] := by
    clear input
    induction seen <;> simp_all
  unfold Network.realizes
  rw [input, tagged, List.perm_singleton]
  constructor
  · rintro ⟨_, ⟨order, equal⟩, produced, linked⟩
    obtain ⟨⟨_, last, clock⟩, rfl, rfl⟩ := List.map_eq_singleton_iff.mp equal
    refine ⟨last, clock, rfl, order, ?_, ?_⟩
    · simpa [Tagged.tag, List.flatMap_map, singles] using produced
    · simpa [Tagged.tag, List.flatMap_map, singles, balance, empty] using linked
  · rintro ⟨last, clock, rfl, order, produced, linked⟩
    refine ⟨fun v _ => valid v, ⟨order, rfl⟩, ?_, ?_⟩
    · simpa [Tagged.tag, List.flatMap_map, singles] using produced
    · simpa [Tagged.tag, List.flatMap_map, singles, balance, empty] using linked

variable (boundary : InlineMemory.Boundary Key Value)

def inputs (claim : ScalarClient.Claim Control) : List (Input Control Key Value) :=
  Tagged.tag (entries boundary) [claim]

theorem table_iff (claim : ScalarClient.Claim Control) (messages : List (Message Key Value)) :
    (table machine).accepts (inputs boundary claim) messages ↔
    ∃ blocks, Run (step machine) claim.1 blocks claim.2 ∧
      messages.Perm (canonical boundary blocks.flatten) := by
  constructor
  · rintro ⟨visits, valid⟩
    have order := (Network.partition visits).trans
      ((Network.partition (visits.filterMap Sum.getRight?)).map Sum.inr |>.append_left _)
    obtain ⟨last, clock, _, perm, outputs, linked⟩ := (grouped machine claim _ _ messages _ _).mp
      (((table machine).reorder order).mp valid)
    obtain ⟨blocks, run, packets⟩ := follow machine _ _ _ linked
    exact ⟨_, run, outputs.symm.trans ((perm.map Sum.inl).append packets)⟩
  · rintro ⟨blocks, run, outputs⟩
    obtain ⟨rows, last, clock, linked, packets⟩ := build machine run 0 1
    refine ⟨_, (grouped machine claim (entries boundary) (entries boundary) messages
      [(claim, last, clock)] rows).mpr ⟨_, _, rfl, .refl _, ?_, linked⟩⟩
    rw [packets]
    exact outputs.symm

def compile :=
  (rule (Key := Key) (Value := Value)).compile (table machine)
    (layout (table machine) (arity machine) (fixed machine))

theorem compile_iff [DecidableEq Key] (claim : ScalarClient.Claim Control) :
    (compile machine).accepts (inputs boundary claim) [] ↔
    ∃ blocks, Run (step machine) claim.1 blocks claim.2 ∧
      InlineMemory.covered boundary blocks.flatten ∧
      Run KV.step boundary.initial blocks.flatten boundary.finalMap := by
  unfold compile
  rw [Inline.accepts_iff]
  constructor
  · rintro ⟨visits, checked, supported⟩
    obtain ⟨blocks, run, order⟩ := (table_iff machine boundary claim _).mp ⟨visits, checked⟩
    exact ⟨blocks, run, (canonical_iff boundary _).mp (rule.reorder order supported)⟩
  · rintro ⟨blocks, run, cover, memory⟩
    obtain ⟨visits, enabled, consumed, produced, balanced⟩ :=
      (table_iff machine boundary claim _).mpr ⟨blocks, run, .refl _⟩
    exact ⟨visits, ⟨enabled, consumed, .refl _, balanced⟩,
      rule.reorder produced.symm ((canonical_iff boundary _).mpr ⟨cover, memory⟩)⟩

end ZkEvm.Lowering.OpenClient
