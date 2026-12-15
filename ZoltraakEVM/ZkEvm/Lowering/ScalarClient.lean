import ZkEvm.Lowering.InlineMemory
import ZkEvm.Spine

/-! A component transition issues an ordered block of scalar accesses.
The control ticket carries both the visit number and the next cell timestamp.
The memory proof needs no intermediate request network. -/
set_option autoImplicit false
namespace ZkEvm.Lowering.ScalarClient
open InlineMemory

structure Machine (Control Key Value : Type) where
  count : Nat
  width : Fin count → Nat
  localStep : Fin count → Control → List (KV.Op Key Value) → Control → Prop

variable {Control Key Value : Type} (machine : Machine Control Key Value)
  (boundary : Boundary Key Value)

abbrev Ticket (Control : Type) := Nat × Nat × Control

structure Work (keys : List Key) where
  source : Ticket Control
  next : Control
  tag : Fin machine.count
  ops : List (KV.Op Key Value)
  fits : ops.length = machine.width tag
  covers : ∀ op ∈ ops, MemoryBus.key op ∈ keys
  valid : machine.localStep tag source.2.2 ops next

abbrev Row := Work machine boundary.keys

def target (row : Row machine boundary) : Ticket Control :=
  (row.source.1 + 1, row.source.2.1 + row.ops.length, row.next)

def events (row : Row machine boundary) : List (Message Key Value) :=
  (row.ops.zipIdx row.source.2.1).map Sum.inr

def balance (start finish : Ticket Control) (rows : List (Row machine boundary)) :=
  (start :: rows.map (target machine boundary)).Perm (finish :: rows.map Work.source)

def step : Step Control (List (KV.Op Key Value)) := fun before ops after =>
  covered boundary ops ∧ ∃ tag, ops.length = machine.width tag ∧ machine.localStep tag before ops after

def numbered (ops : List (KV.Op Key Value)) (clock : Nat) : List (Message Key Value) :=
  (ops.zipIdx clock).map Sum.inr

private theorem noCycles {rows : List (Row machine boundary)}
    (balanced : (rows.map (target machine boundary)).Perm (rows.map Work.source)) : rows = [] := by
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

private theorem follow (rows : List (Row machine boundary)) (start finish : Ticket Control)
    (balanced : balance machine boundary start finish rows) :
    ∃ blocks, Run (step machine boundary) start.2.2 blocks finish.2.2 ∧
      (rows.flatMap (events machine boundary)).Perm (numbered blocks.flatten start.2.1) := by
  suffices aux : ∀ fuel : Nat, ∀ (rows : List (Row machine boundary)) (start : Ticket Control),
      rows.length < fuel → balance machine boundary start finish rows →
      ∃ blocks, Run (step machine boundary) start.2.2 blocks finish.2.2 ∧
        (rows.flatMap (events machine boundary)).Perm (numbered blocks.flatten start.2.1) from
    aux _ rows start (Nat.lt_succ_self _) balanced
  intro fuel
  induction fuel with
  | zero => intros; omega
  | succ fuel smaller =>
    intro rows start short chain
    rcases List.mem_cons.mp (chain.mem_iff.mp List.mem_cons_self) with equal | member
    · subst start
      obtain rfl := noCycles machine boundary chain.cons_inv
      exact ⟨[], .nil _, .refl _⟩
    obtain ⟨row, present, rfl⟩ := List.mem_map.mp member
    obtain ⟨before, after, rfl⟩ := List.mem_iff_append.mp present
    have order : (before ++ row :: after).Perm (row :: (before ++ after)) := List.perm_middle
    have bound := order.length_eq
    rw [List.length_cons] at bound
    have moved := ((order.map (target machine boundary)).symm.cons row.source).trans
      (chain.trans ((order.map Work.source).cons _))
    have tail := (moved.trans (List.Perm.swap _ _ _)).cons_inv
    obtain ⟨blocks, run, packets⟩ :=
      smaller (before ++ after) (target machine boundary row) (by omega) tail
    refine ⟨row.ops :: blocks, .cons ⟨row.covers, row.tag, row.fits, row.valid⟩ run,
      (order.flatMap_right _).trans ?_⟩
    simp only [numbered, List.flatten_cons, List.zipIdx_append, List.map_append, List.flatMap_cons]
    exact packets.append_left _

private theorem build {start finish blocks}
    (run : Run (step machine boundary) start blocks finish) (index clock : Nat) :
    ∃ rows last endClock,
      balance machine boundary (index, clock, start) (last, endClock, finish) rows ∧
      rows.flatMap (events machine boundary) = numbered blocks.flatten clock := by
  induction run generalizing index clock with
  | nil => exact ⟨[], index, clock, .refl _, rfl⟩
  | @cons start ops next rest finish first _ shorter =>
    obtain ⟨cover, tag, fits, valid⟩ := first
    obtain ⟨rows, last, endClock, linked, packets⟩ := shorter (index + 1) (clock + ops.length)
    let row : Row machine boundary := ⟨(index, clock, start), next, tag, ops, fits, cover, valid⟩
    refine ⟨row :: rows, last, endClock, (linked.cons _).trans (.swap _ _ _), ?_⟩
    simp only [List.flatMap_cons, packets, numbered, List.flatten_cons, List.zipIdx_append, List.map_append]
    rfl

abbrev Claim (Control : Type) := Control × Control

abbrev table : Network (Claim Control) (Message Key Value) (Ticket Control) where
  Visit := (Claim Control × Nat × Nat) ⊕ Row machine boundary
  count := machine.count + 1
  tag := Sum.elim (fun _ => 0) (fun row => row.tag.succ)
  sends := Fin.cases (boundary.keys.length + 1) (fun tag => machine.width tag + 1)
  receives := Fin.cases 2 (fun _ => 1)
  check _ := True
  ports
    | .inl (claim, last, clock) =>
      {consume := [claim], produce := boundary.keys.map Sum.inl
       send := [(0, 1, claim.1)], receive := [(last, clock, claim.2)]}
    | .inr row =>
      {produce := events machine boundary row, send := [target machine boundary row],
       receive := [row.source]}

def arity : Fin (machine.count + 1) → Nat := Fin.cases boundary.keys.length machine.width

theorem fixed (visit : (table machine boundary).Visit) (_valid : (table machine boundary).valid visit) :
    ((table machine boundary).ports visit).produce.length =
      arity machine boundary ((table machine boundary).tag visit) := by
  cases visit with
  | inl => simp [arity]
  | inr row => simp [arity, events, row.fits]

private theorem singles {Source Target : Type} (items : List Source) (value : Source → Target) :
    (items.flatMap fun item => [value item]) = items.map value := by
  induction items <;> simp_all

private theorem grouped (claim : Claim Control) (messages : List (Message Key Value))
    (bounds : List (Claim Control × Nat × Nat)) (rows : List (Row machine boundary)) :
    (table machine boundary).realizes [claim] messages (Tagged.tag bounds rows) ↔
    ∃ last clock, bounds = [(claim, last, clock)] ∧
      (boundary.keys.map Sum.inl ++ rows.flatMap (events machine boundary)).Perm messages ∧
      balance machine boundary (0, 1, claim.1) (last, clock, claim.2) rows := by
  have valid : ∀ visit, (table machine boundary).valid visit := by
    intro visit
    cases visit with
    | inl => simp [Network.valid]
    | inr row => simp [Network.valid, events, row.fits]
  cases bounds with
  | nil =>
    have empty : (rows.flatMap fun _ => ([] : List (Claim Control))) = [] := by
      induction rows <;> simp_all
    simp [Network.realizes, valid, Tagged.tag, List.flatMap_map, empty, List.perm_singleton]
  | cons bound rest =>
    rcases bound with ⟨other, last, clock⟩
    cases rest <;> simp [Network.realizes, valid, Tagged.tag, List.flatMap_map,
      singles, List.perm_singleton, balance]
    constructor
    · rintro ⟨rfl, outputs, linked⟩
      exact ⟨_, _, ⟨rfl, rfl, rfl⟩, outputs, linked⟩
    · rintro ⟨_, _, ⟨rfl, rfl, rfl⟩, outputs, linked⟩
      exact ⟨rfl, outputs, linked⟩

theorem table_iff (claim : Claim Control) (messages : List (Message Key Value)) :
    (table machine boundary).accepts [claim] messages ↔
    ∃ blocks, Run (step machine boundary) claim.1 blocks claim.2 ∧
      messages.Perm (canonical boundary blocks.flatten) := by
  constructor
  · rintro ⟨visits, valid⟩
    obtain ⟨last, clock, _, outputs, linked⟩ := (grouped machine boundary claim messages _ _).mp
      (((table machine boundary).reorder (Network.partition visits)).mp valid)
    obtain ⟨blocks, run, order⟩ := follow machine boundary _ _ _ linked
    exact ⟨_, run, outputs.symm.trans (order.append_left _)⟩
  · rintro ⟨blocks, run, outputs⟩
    obtain ⟨rows, last, clock, linked, packets⟩ := build machine boundary run 0 1
    refine ⟨_, (grouped machine boundary claim messages [(claim, last, clock)] rows).mpr
      ⟨_, _, rfl, ?_, linked⟩⟩
    rw [packets]
    exact outputs.symm

theorem cover {start finish blocks} (run : Run (step machine boundary) start blocks finish) :
    covered boundary blocks.flatten := by
  induction run with
  | nil => simp [covered]
  | cons first _ shorter =>
    rw [List.flatten_cons]
    exact List.forall_mem_append.mpr ⟨first.1, shorter⟩

variable [DecidableEq Key]

def program : IR4 (Claim Control) (protocol boundary) (Ticket Control) where
  table := table machine boundary
  shape := by
    intro claim messages accepted
    obtain ⟨blocks, run, order⟩ := (table_iff machine boundary ..).mp accepted
    exact ⟨_, order, cover machine boundary run⟩

theorem program_iff (claim : Claim Control) :
    (program machine boundary).accepts claim ↔
    ∃ blocks, Run (step machine boundary) claim.1 blocks claim.2 ∧
      Run KV.step boundary.initial blocks.flatten boundary.finalMap := by
  constructor
  · rintro ⟨messages, emitted, accepted⟩
    obtain ⟨blocks, run, perm⟩ := (table_iff machine boundary ..).mp emitted
    have domain := (program machine boundary).shape claim messages emitted
    exact ⟨_, run, (canonical_iff boundary _ (cover machine boundary run)).mp
      ((correct boundary _ _ domain perm.symm).mpr accepted)⟩
  · rintro ⟨blocks, run, memory⟩
    exact ⟨_, (table_iff machine boundary ..).mpr ⟨_, run, .refl _⟩,
      _, .refl _, cover machine boundary run, memory⟩

def compile :=
  (rule boundary).compile (table machine boundary)
    (layout boundary (table machine boundary) (arity machine boundary) (fixed machine boundary))

theorem compile_iff (claim : Claim Control) :
    (compile machine boundary).accepts [claim] [] ↔
    ∃ blocks, Run (step machine boundary) claim.1 blocks claim.2 ∧
      Run KV.step boundary.initial blocks.flatten boundary.finalMap :=
  ((rule boundary).compile_iff (correct boundary) (program machine boundary) _ claim).trans
    (program_iff machine boundary claim)

end ZkEvm.Lowering.ScalarClient
