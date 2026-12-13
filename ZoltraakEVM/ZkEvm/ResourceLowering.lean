import ZkEvm.ResourceCost

/-! Resource budgets are determined by the projected source histories.
Each bound applies to the actual witness used by the sparse checker. -/
set_option autoImplicit false
namespace ZkEvm

namespace Offline
variable {K V : Type} [DecidableEq K]

/-- One boundary token per distinct key on each side of the permutation. -/
theorem support (ops : List (KV.Op K V)) :
    (MemoryBus.touched ops).length ≤ ops.length := by
  induction ops with
  | nil => exact Nat.le_refl 0
  | cons op ops ih =>
    simp only [MemoryBus.touched,List.length_cons]
    split <;> (try simp only [List.length_cons]) <;> omega

def budgeted (budget : Nat) (m : KV.Map K V) (ops : List (KV.Op K V)) (t : KV.Map K V) : Prop :=
  check m ops t ∧ ops.length ≤ budget ∧
    ops.length + (MemoryBus.touched ops).length ≤ 2 * budget

theorem budgeted_iff {budget : Nat} {ops : List (KV.Op K V)} (fits : ops.length ≤ budget)
    (m t : KV.Map K V) : budgeted budget m ops t ↔ check m ops t := by
  have := support ops
  exact ⟨And.left, fun ok => ⟨ok,fits,by omega⟩⟩

end Offline

namespace Evm.Machine
variable {S R K X B : Type} [DecidableEq K] (b : Boundary S R B) (other : Step B X)

/-- The extension remains a parameter. Budgets count primitive accesses by
resource and by frame, before any encoding of keys or values. -/
def budgeted : Checks S R K X :=
  { offline (K := K) b other with
    control := fun es => History.callers
      (Offline.budgeted (es.map Context.price).sum) b.limit es
    stack := fun es => ∃ h ops t, History.Emits StackRam.emit 0 es ops h ∧
      Offline.budgeted (es.map StackRam.price).sum (fun _ => 0) ops t
    memory := fun es => ∃ t : Memory.State,
      Run Memory.metaStep Memory.init.words es t.words ∧
      Offline.budgeted (es.map Memory.price).sum Memory.init.bytes
        (es.flatMap Memory.lower) t.bytes
    slots := fun q es => History.journal
      (Offline.budgeted (es.map Journal.price).sum) (b.slots q) es (b.slotsEnd q)
    objects := fun q es => ∃ t,
      Offline.budgeted (es.map Objects.price).sum (b.objects q)
        (es.flatMap Objects.lower) t ∧ b.objectsEnd q t }

theorem budgeted_agrees : Agrees (logical b other) (budgeted (K := K) b other) where
  control es := by
    apply (offline_agrees (K := K) b other).control es |>.trans
    refine exists_congr fun c => exists_congr fun ops => exists_congr fun t => ?_
    constructor
    · rintro ⟨run,a,d,ok⟩
      exact ⟨run,a,d,(Offline.budgeted_iff (Nat.le_of_eq (Context.cost run)) _ _).mpr ok⟩
    · rintro ⟨run,a,d,ok⟩
      exact ⟨run,a,d,ok.1⟩
  stack es := by
    apply (offline_agrees (K := K) b other).stack es |>.trans
    refine exists_congr fun h => exists_congr fun ops => exists_congr fun t => ?_
    exact ⟨fun ⟨run,ok⟩ => ⟨run,(Offline.budgeted_iff (Nat.le_of_eq (StackRam.cost run)) _ _).mpr ok⟩,
      fun ⟨run,ok⟩ => ⟨run,ok.1⟩⟩
  memory es := by
    apply (offline_agrees (K := K) b other).memory es |>.trans
    exact exists_congr fun _ => and_congr Iff.rfl
      (Offline.budgeted_iff (Nat.le_of_eq (Memory.cost es)) _ _).symm
  slots q es := by
    apply (offline_agrees (K := K) b other).slots q es |>.trans
    refine exists_congr fun book => exists_congr fun ops => exists_congr fun t => ?_
    constructor
    · rintro ⟨run,empty,ok,post⟩
      have cost := Journal.cost run
      have fits : ops.length ≤ (es.map Journal.price).sum :=
        Nat.le_trans (Nat.le_add_right _ _) (by simpa using cost)
      exact ⟨run,empty,(Offline.budgeted_iff fits _ _).mpr ok,post⟩
    · rintro ⟨run,empty,ok,post⟩
      exact ⟨run,empty,ok.1,post⟩
  objects q es := by
    apply (offline_agrees (K := K) b other).objects q es |>.trans
    exact exists_congr fun _ => and_congr
      (Offline.budgeted_iff (Nat.le_of_eq (Objects.cost es)) _ _).symm Iff.rfl
  extra _ _ := Iff.rfl

end Evm.Machine
end ZkEvm
