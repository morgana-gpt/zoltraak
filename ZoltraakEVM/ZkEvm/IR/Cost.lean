import ZkEvm.IR.Program
import ZkEvm.ResourceCost

/-! Count data-cell accesses, excluding height checks, shape constraints,
boundary tokens and the encoding width of the payload. -/
set_option autoImplicit false
namespace ZkEvm.IR

variable {V K : Type}

namespace Stack

def price : Op V → Nat
  | .replace xs ys => xs.length + ys.length
  | .peek .. => 1
  | .height _ | .reset => 0

theorem cost {h t ops} {es : List (Op V)} (trace : History.Emits emit h es ops t) :
    ops.length = (es.map price).sum := by
  have reads (n : Nat) (xs : List V) : (pops n xs).length = xs.length := by
    induction xs generalizing n with
    | nil => rfl
    | cons _ _ ih => simp [pops, ih]
  have writes (n : Nat) (xs : List V) : (pushes n xs).length = xs.length := by
    induction xs with
    | nil => rfl
    | cons _ _ ih => simp [pushes, ih]
  refine History.exact_cost _ ?_ trace
  intro a e xs b h
  cases e <;> simp only [emit] at h <;> rcases h with ⟨_,h⟩
  all_goals simp_all [price]

end Stack

namespace Log

def Batch.cost (x : Batch K V) :=
  x.map.length + (x.undo.map Stack.price).sum + (x.cuts.map Stack.price).sum

def price : Cmd K V → Nat
  | .act (.read ..) => 1
  | .act (.write ..) => 5
  | .save | .release | .restore => 1

private theorem pays {e : Cmd K V} {x b t}
    (issue : Issue e x) (replay : Replay b x t) :
    x.cost + 2 * t.undo.length ≤ price e + 2 * b.undo.length := by
  have r := replay.1
  cases issue with
  | release mark d =>
    cases d <;> simp [head,empty,Stack.step] at r <;>
      simp [Batch.cost,price,Stack.price,r]
  | restore mark xs =>
    simp [head,empty,Stack.step] at r
    simp [Batch.cost,price,Stack.price,r.1]
    omega
  | _ =>
    simp [head,empty,Stack.step] at r
    simp [Batch.cost,price,Stack.price]
    all_goals
      first | rw [r] | rw [r.2] | rw [r.1]
      try simp only [List.length_cons]
      omega

/-- Each logged write pays for two map accesses and one private push,
and reserves two more accesses for a possible inverse write and pop. -/
theorem cost {es : List (Cmd K V)} {x b t}
    (low : Lower es x) (replay : Replay b x t) :
    x.cost + 2 * t.undo.length ≤ (es.map price).sum + 2 * b.undo.length := by
  induction low generalizing b with
  | nil =>
    have r := empty.mp replay.1
    simp [Batch.cost,r]
  | @cons e es x y first rest ih =>
    obtain ⟨u,a,r⟩ := Run.splitAt x.undo y.undo replay.1
    obtain ⟨c,d,s⟩ := Run.splitAt x.cuts y.cuts replay.2
    have headCost := pays (b := b) (t := ⟨u,c⟩) first ⟨a,d⟩
    have tailCost := ih (b := ⟨u,c⟩) ⟨r,s⟩
    simp only [Batch.cost,List.length_append,List.map_append,List.sum_append,
      List.map_cons,List.sum_cons] at *
    omega

end Log
end ZkEvm.IR
