import ZkEvm.EVM.Roots.Opening

/-! Extract the persistent write set directly from declaration endpoints.
Private declaration order, padding and rolled-back writes disappear. -/
set_option autoImplicit false
namespace ZkEvm.EVM.Roots
open Scalar Lowering

deriving instance DecidableEq for Header, Datum

def SameChanges (left right : Boundary) : Prop :=
  ∀ key, (left.initial key = left.finalMap key ∧ right.initial key = right.finalMap key) ∨
    (left.initial key = right.initial key ∧ left.finalMap key = right.finalMap key)

theorem frame {devices left right before result cursor steps}
    (one : Trace devices left before result cursor steps)
    (two : Trace devices right before result cursor steps)
    (same : ∀ key ∈ left.keys, key ∈ right.keys → left.initial key = right.initial key) :
    SameChanges left right := by
  have leftRun := (separate devices one.1).2
  have rightRun := (separate devices two.1).2
  intro key
  by_cases written : key ∈ MemoryBus.touched steps.flatten
  · obtain ⟨op, member, rfl⟩ := (MemoryBus.touched_exact ..).mp written
    have equal := same _ (one.2 op member) (two.2 op member)
    exact .inr ⟨equal, MemoryBus.preserve leftRun rightRun _ equal⟩
  · exact .inl ⟨(((MemoryBus.sparse ..).mp leftRun).1 _ written).symm,
      (((MemoryBus.sparse ..).mp rightRun).1 _ written).symm⟩

inductive Field where
  | account
  | destroyed
  | slot (generation : Nat) (key : Word)
  deriving DecidableEq

structure Write where
  owner : Address
  field : Field
  value : Datum
  deriving DecidableEq

def Write.cell (entry : Write) : Cell :=
  .state (match entry.field with
    | .account => .account entry.owner
    | .destroyed => .destroyed entry.owner
    | .slot generation key => .slot entry.owner generation key)

def payload : Value → Datum
  | .state value => value
  | _ => .empty

def deltaAt (boundary : Boundary) (cell : Cell) : Option Write :=
  let before := payload (boundary.initial cell)
  let after := payload (boundary.finalMap cell)
  if before = after then none else
  match cell with
  | .state (.account owner) => some ⟨owner, .account, after⟩
  | .state (.destroyed owner) => some ⟨owner, .destroyed, after⟩
  | .state (.slot owner generation key) => some ⟨owner, .slot generation key, after⟩
  | _ => none

private theorem origin {boundary : Boundary} {key : Cell} {entry : Write}
    (found : deltaAt boundary key = some entry) : entry.cell = key := by
  dsimp only [deltaAt] at found
  split at found
  · contradiction
  · split at found <;> cases found <;> rfl

private theorem changes_eq {left right : Boundary} (same : SameChanges left right) :
    deltaAt left = deltaAt right := by
  funext key
  unfold deltaAt
  rcases same key with ⟨a, b⟩ | ⟨a, b⟩ <;> simp only [a, b, ↓reduceIte]

def changes (boundary : Boundary) := boundary.keys.filterMap (deltaAt boundary)

theorem change_iff (boundary : Boundary) (entry : Write) :
    entry ∈ changes boundary ↔ deltaAt boundary entry.cell = some entry := by
  rw [changes, List.mem_filterMap]
  constructor
  · rintro ⟨key, _, found⟩
    rwa [origin found]
  · intro found
    refine ⟨_, ?_, found⟩
    apply Classical.byContradiction
    intro absent
    simp [deltaAt, boundary.unchanged entry.cell absent] at found

private theorem distinct (boundary : Boundary) : (changes boundary).Nodup := by
  apply List.Pairwise.filterMap _ _ boundary.unique
  intro a b different x hx y hy equal
  subst y
  exact different ((origin hx).symm.trans (origin hy))

def Field.rank : Field → Nat
  | .account => 0
  | .destroyed => 1
  | .slot generation key => 2 + key.toNat + 2^256 * generation

def Write.rank (entry : Write) := entry.owner.toNat + 2^160 * entry.field.rank

private theorem rank_key {x y : Write} (equal : x.rank = y.rank) : x.cell = y.cell := by
  unfold Write.rank at equal
  have a := x.owner.isLt
  have b := y.owner.isLt
  have owner : x.owner = y.owner := BitVec.eq_of_toNat_eq (by omega)
  have field : x.field.rank = y.field.rank := by omega
  unfold Write.cell
  rw [owner]
  generalize x.field = first at field ⊢
  generalize y.field = second at field ⊢
  cases first <;> cases second <;> simp [Field.rank] at field ⊢ <;> try omega
  all_goals
    rename_i g k h l
    have := k.isLt
    have := l.isLt
    exact ⟨by omega, BitVec.eq_of_toNat_eq (by omega)⟩

def ordered (boundary : Boundary) := (changes boundary).mergeSort fun a b => a.rank ≤ b.rank

theorem ordered_eq {left right : Boundary} (same : SameChanges left right) :
    ordered left = ordered right := by
  have perm : (changes left).Perm (changes right) := by
    apply (List.perm_ext_iff_of_nodup (distinct left) (distinct right)).mpr
    intro entry
    rw [change_iff, change_iff, changes_eq same]
  have sorted (b : Boundary) : (ordered b).Pairwise (fun a c => decide (a.rank ≤ c.rank) = true) :=
    List.pairwise_mergeSort (by simp; intros; omega) (by simp; intros; omega) _
  have reorder (b : Boundary) : (ordered b).Perm (changes b) := List.mergeSort_perm ..
  refine List.Perm.eq_of_pairwise ?_ (sorted left) (sorted right)
    ((reorder left).trans (perm.trans (reorder right).symm))
  intro a b first second ab ba
  have key := rank_key (x := a) (y := b) (Nat.le_antisymm (of_decide_eq_true ab) (of_decide_eq_true ba))
  have found := (change_iff left a).mp ((reorder left).mem_iff.mp first)
  rw [key, changes_eq same] at found
  exact Option.some.inj (found.symm.trans ((change_iff right b).mp ((reorder right).mem_iff.mp second)))

end ZkEvm.EVM.Roots
