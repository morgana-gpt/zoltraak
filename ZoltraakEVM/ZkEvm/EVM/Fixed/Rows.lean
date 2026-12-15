import ZkEvm.EVM.Fixed.Compact
import ZkEvm.EVM.Fixed.Chain

/-! Endpoint maps occur only in the proof. The declaration stream carries
one cell, its initial value and its final value at a time. -/
set_option autoImplicit false
namespace ZkEvm.EVM.Fixed
open Scalar Lowering

abbrev Row := PublicMemory.Declaration Cell Value
abbrev Wire := OpenClient.Input Compact Cell Value

/-- At most five scalar coordinates. The code index alternates between
the raw word and its masked instruction word. Storage is owner-major. -/
def order : Cell → List Nat
  | .stack frame index => [0, frame, index]
  | .block (.ram frame) index => [1, frame, index]
  | .block (.input id) index => [2, id, index]
  | .block (.native id) index => [3, id, index]
  | .block (.log id) index => [4, id, index]
  | .context id => [5, id]
  | .calldata id => [6, id]
  | .output id => [7, id]
  | .parent depth => [8, depth]
  | .undo index => [9, index]
  | .environment opcode index => [10, opcode, index]
  | .logOwner id => [11, id]
  | .logTopic id pos => [12, id, pos]
  | .logSize id => [13, id]
  | .original owner key => [14, owner.toNat, key.toNat]
  | .cardinality owner => [15, owner.toNat]
  | .state (.warm owner) => [16, owner.toNat]
  | .state (.warmSlot owner key) => [17, owner.toNat, key.toNat]
  | .state (.transient owner key) => [18, owner.toNat, key.toNat]
  | .state (.created owner) => [19, owner.toNat]
  | .state .refund => [20]
  | .state .logs => [21]
  | .state (.account owner) => [22, owner.toNat, 0]
  | .state (.destroyed owner) => [22, owner.toNat, 1]
  | .state (.slot owner generation key) => [22, owner.toNat, 2, generation, key.toNat]
  | .block (.code id) index => [23, id, 0, index, 0]
  | .starts id index => [23, id, 0, index, 1]
  | .metadata id => [23, id, 1]

def prior (left right : Row) := order left.1 < order right.1
def Sorted (rows : List Row) := rows.Pairwise prior

def Next (cursor : Option Cell) (rows : List Row) (last : Option Cell) : Prop :=
  Sorted rows ∧ (∀ key ∈ cursor, ∀ row ∈ rows, order key < order row.1) ∧
  last = (rows.getLast?.map Prod.fst).or cursor

theorem Next.join {a b c left right} (one : Next a left b) (two : Next b right c) :
    Next a (left ++ right) c := by
  obtain ⟨first, earlier, rfl⟩ := one
  obtain ⟨second, later, rfl⟩ := two
  rcases List.eq_nil_or_concat left with rfl | ⟨init, finalRow, rfl⟩
  · simpa [Next, second] using later
  rw [List.concat_eq_append] at *
  simp only [List.getLast?_concat, Option.map_some] at later ⊢
  have last := later finalRow.1 rfl
  have split : init.Pairwise prior ∧ [finalRow].Pairwise prior ∧
      ∀ x ∈ init, ∀ y ∈ [finalRow], prior x y := List.pairwise_append.mp first
  refine ⟨List.pairwise_append.mpr ⟨first, second, ?_⟩, ?_, ?_⟩
  · intro x mem y present
    rcases List.mem_append.mp mem with h | h
    · exact List.lt_trans (split.2.2 x h _ (by simp)) (last _ present)
    · obtain rfl := List.mem_singleton.mp h
      exact last _ present
  · intro key member row present
    rcases List.mem_append.mp present with h | h
    · exact earlier key member row h
    · exact List.lt_trans (earlier key member finalRow (by simp)) (last row h)
  · rw [List.getLast?_append, List.getLast?_concat]
    cases right.getLast? <;> rfl

theorem Sorted.nodup {rows} (sorted : Sorted rows) : (rows.map Prod.fst).Nodup := by
  rw [List.Nodup, List.pairwise_map]
  apply List.Pairwise.imp _ sorted
  intro a b lt same
  exact List.lt_irrefl _ (show order a.1 < order a.1 by unfold prior at lt; rw [← same] at lt; exact lt)

def readPair (key : Cell) : List Row → Value × Value
  | [] => (.zero, .zero)
  | row :: rows => if row.1 = key then row.2 else readPair key rows

def boundary (rows : List Row) (sorted : Sorted rows) : Boundary where
  keys := rows.map Prod.fst
  unique := sorted.nodup
  initial key := (readPair key rows).1
  finalMap key := (readPair key rows).2
  unchanged := by
    intro key absent
    have missing : readPair key rows = (.zero, .zero) := by
      clear sorted
      induction rows with
      | nil => rfl
      | cons row rows shorter =>
        simp only [List.map_cons, List.mem_cons, not_or] at absent
        simp [readPair, Ne.symm absent.1, shorter absent.2]
    rw [missing]

theorem fields {rows} (sorted : Sorted rows) {row : Row} (present : row ∈ rows) :
    readPair row.1 rows = row.2 := by
  have unique := sorted.nodup
  clear sorted
  induction rows with
  | nil => contradiction
  | cons first rest shorter =>
    obtain ⟨absent, later⟩ := List.nodup_cons.mp unique
    rcases List.mem_cons.mp present with rfl | tail
    · simp [readPair]
    · have different : first.1 ≠ row.1 := fun same =>
        absent (same.symm ▸ List.mem_map_of_mem tail)
      simp [readPair, different, shorter tail later]

theorem entries (rows) (sorted : Sorted rows) :
    PublicMemory.entries (boundary rows sorted) = rows := by
  simp only [PublicMemory.entries, boundary, List.map_map]
  apply List.map_congr_left (l := rows) (g := id) (by
    intro row present
    simp [fields sorted present]) |>.trans
  exact List.map_id _

def changed (row : Row) : Bool :=
  match row.1 with
  | .state (.account _) | .state (.destroyed _) | .state (.slot ..) => decide (row.2.1 ≠ row.2.2)
  | _ => false

def changes (rows : List Row) := rows.filter changed

private theorem shared {left right} (a : Sorted left) (b : Sorted right)
    (same : Roots.SameChanges (boundary left a) (boundary right b))
    (row : Row) (member : row ∈ changes left) : row ∈ changes right := by
  obtain ⟨present, written⟩ := List.mem_filter.mp member
  have ne : row.2.1 ≠ row.2.2 := by
    unfold changed at written
    split at written <;> simp only [decide_eq_true_eq, Bool.false_eq_true] at written <;> assumption
  have known := fields a present
  have leftNe : (boundary left a).initial row.1 ≠ (boundary left a).finalMap row.1 := by
    simpa only [boundary, known] using ne
  rcases same row.1 with ⟨sameLeft, _⟩ | ⟨init, finalValue⟩
  · exact (leftNe sameLeft).elim
  have declared : row.1 ∈ (boundary right b).keys := by
    apply Classical.byContradiction
    intro missing
    exact leftNe (init.trans (((boundary right b).unchanged _ missing).symm.trans finalValue.symm))
  obtain ⟨other, there, key⟩ := List.mem_map.mp declared
  have pair : row.2 = other.2 := by
    rw [← known, ← fields b there]
    rw [key]
    exact Prod.ext init finalValue
  rw [show row = other from Prod.ext key.symm pair] at written ⊢
  exact List.mem_filter.mpr ⟨there, written⟩

theorem same_changes {left right} (a : Sorted left) (b : Sorted right)
    (same : Roots.SameChanges (boundary left a) (boundary right b)) :
    changes left = changes right := by
  have reverse : Roots.SameChanges (boundary right b) (boundary left a) := by
    intro key
    rcases same key with ⟨s,t⟩ | ⟨s,t⟩
    · exact .inl ⟨t,s⟩
    · exact .inr ⟨s.symm,t.symm⟩
  have ordered (xs) (ordered : Sorted xs) : Sorted (changes xs) := ordered.filter _
  have unique (xs) (s : Sorted xs) : (changes xs).Nodup :=
    by
      apply List.Pairwise.imp _ (ordered xs s)
      intro a b h e
      subst a
      exact List.lt_irrefl _ h
  have perm := (List.perm_ext_iff_of_nodup (unique _ a) (unique _ b)).mpr
    (fun row => ⟨shared a b same row, shared b a reverse row⟩)
  apply List.Perm.eq_of_pairwise _ (ordered _ a) (ordered _ b) perm
  intro x y _ _ lt gt
  exact (List.lt_asymm lt gt).elim

end ZkEvm.EVM.Fixed
