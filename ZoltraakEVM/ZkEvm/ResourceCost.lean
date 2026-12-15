import ZkEvm.MachineOffline

/-! Primitive map accesses for arbitrary histories. These prices exclude
metadata transitions, auxiliary stacks and the encoding of a cell. -/
set_option autoImplicit false
namespace ZkEvm

namespace History
variable {D E A : Type} {emit : Emit D E A} {s t : D} {es : List E} {xs : List A}

/-- Any exact per-operation count lifts to the same emitted trace. -/
theorem exact_cost (price : E → Nat)
    (localCost : ∀ d e ops d', emit d e ops d' → ops.length = price e)
    (run : Emits emit s es xs t) : xs.length = (es.map price).sum := by
  induction run with
  | nil => rfl
  | cons head _ ih => simp [localCost _ _ _ _ head,ih]

/-- Credit carried by private service state can pay for deferred work. -/
theorem amortized (price : E → Nat) (credit : D → Nat)
    (pays : ∀ d e ops d', emit d e ops d' → ops.length + credit d' ≤ price e + credit d)
    (run : Emits emit s es xs t) :
    xs.length + credit t ≤ (es.map price).sum + credit s := by
  induction run with
  | nil => simp
  | cons head _ ih =>
    have := pays _ _ _ _ head
    simp only [List.length_append,List.map_cons,List.sum_cons]
    omega
end History

namespace Evm
theorem StackRam.replace_cost (h k : Nat) (xs ys : Stack.State) (ops : List StackRam.Access)
    (pass : StackRam.emit h (.replace xs ys) ops k) :
    ops.length = xs.length + ys.length := by
  have reads (n : Nat) (ws : Stack.State) : (StackRam.pops n ws).length = ws.length := by
    induction ws generalizing n with
    | nil => rfl
    | cons _ _ ih => simp [StackRam.pops, ih]
  have writes (n : Nat) (ws : Stack.State) : (StackRam.pushes n ws).length = ws.length := by
    induction ws with
    | nil => rfl
    | cons _ _ ih => simp [StackRam.pushes, ih]
  obtain ⟨_,_,_,rfl⟩ := pass
  simp [reads,writes]

def StackRam.price : Stack.Op → Nat
  | .replace xs ys => xs.length + ys.length
  | .peek .. => 1
  | .height _ => 0

theorem StackRam.cost {s t es ops} (run : History.Emits StackRam.emit s es ops t) :
    ops.length = (es.map StackRam.price).sum := by
  refine History.exact_cost _ ?_ run
  intro h e xs k pass
  cases e with
  | replace a b => exact StackRam.replace_cost h k a b xs pass
  | peek => obtain ⟨_,_,rfl⟩ := pass; rfl
  | height => obtain ⟨_,_,rfl⟩ := pass; rfl

def Memory.price : Memory.Op → Nat
  | .read _ bs | .write _ bs => bs.length
  | .expand .. | .size .. => 0

theorem Memory.cost (es : List Memory.Op) :
    (es.flatMap Memory.lower).length = (es.map Memory.price).sum := by
  have range (f : Nat → UInt8 → Memory.ByteOp) (a : Nat) (bs : Bytes) :
      (Memory.rangeOps f a bs).length = bs.length := by
    induction bs generalizing a with
    | nil => rfl
    | cons _ _ ih => simp [Memory.rangeOps,ih]
  induction es with
  | nil => rfl
  | cons e _ ih => cases e <;> simp [Memory.lower, Memory.price,range,ih]

def Objects.price : Objects.Op → Nat
  | .publish .. => 2
  | .read .. => 1

theorem Objects.cost (es : List Objects.Op) :
    (es.flatMap Objects.lower).length = (es.map Objects.price).sum := by
  induction es with
  | nil => rfl
  | cons e _ ih =>
    rw [List.flatMap_cons,List.length_append,ih]
    cases e <;> rfl

end Evm

variable {K V C E : Type}

def Context.price : Context.Event C E → Nat
  | .act .. => 0
  | .enter .. | .leave .. => 1

theorem Context.cost {limit s t xs} {es : List (Context.Event C E)}
    (run : History.Emits (History.calls limit) s es xs t) :
    xs.length = (es.map Context.price).sum := by
  refine History.exact_cost _ ?_ run
  intro d e ops u h
  cases e <;> simp only [History.calls,Context.lower] at h <;>
    split at h <;> cases h <;> rfl

/-- A write can pay for one exchange and one future undo. -/
def Journal.price : Scope.Cmd (KV.Op K V) → Nat
  | .act (.read ..) => 1
  | .act (.write ..) | .act (.exchange ..) => 2
  | .save | .release | .restore => 0

theorem Journal.cost {s t : Journal.Book K V} {es xs}
    (run : History.Emits History.undo s es xs t) :
    xs.length + t.undo.length ≤ (es.map Journal.price).sum + s.undo.length := by
  refine History.amortized _ (fun b => b.undo.length) ?_ run
  rintro b e ops u ⟨hint,h⟩
  cases e with
  | act op =>
    cases op with
    | read => cases h; simp [Journal.price]
    | exchange =>
      simp only [Journal.expand] at h
      split at h <;> cases h <;> simp [Journal.price] <;> omega
    | write =>
      simp only [Journal.expand] at h
      split at h
      · cases h; simp [Journal.price]
      · cases hint <;> cases h; simp [Journal.price]; omega
  | save => cases h; simp [Journal.price]
  | release =>
    cases eq : b.cuts with
    | nil => simp [Journal.expand,eq] at h
    | cons _ rest =>
      cases rest <;> simp [Journal.expand,eq] at h <;>
        obtain ⟨rfl,rfl⟩ := h <;> simp [Journal.price]
  | restore =>
    cases eq : b.cuts with
    | nil => simp [Journal.expand,eq] at h
    | cons mark rest =>
      by_cases bad : mark > b.undo.length
      · simp [Journal.expand,eq,bad] at h
      simp [Journal.expand,eq,bad] at h
      obtain ⟨rfl,rfl⟩ := h
      simp [Journal.price]

end ZkEvm
