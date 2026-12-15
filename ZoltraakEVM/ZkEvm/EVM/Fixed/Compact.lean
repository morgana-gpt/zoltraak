import ZkEvm.EVM.Roots.Completeness
import ZkEvm.EVM.Scalar.Accelerators

/-! Restrict the actual wire alphabet. No terminating trace is lost,
since an oversized suspension cannot take a scalar step. -/
set_option autoImplicit false
namespace ZkEvm.EVM.Fixed
open Scalar Lowering

def bounded (control : Control) : Prop :=
  match control.1 with
  | .busy work => work.replies.length ≤ 19
  | _ => True

abbrev Compact := {control : Control // bounded control}

def writer (pre : Precompiles) : ScalarClient.Machine Compact Cell Value where
  count := 16
  width := Fin.val
  localStep _ before ops after := fused pre.devices 15 before.val ops after.val

abbrev client (pre : Precompiles) := OpenClient.compile (writer pre)

variable (pre : Precompiles)

theorem sourceBound {start ops last} (head : OpenClient.step (machine pre.devices 15) start ops last) :
    bounded start := by
  obtain ⟨_, _, pieces, positive, _, _, ran, _⟩ := head
  cases ran with
  | nil => contradiction
  | cons first _ =>
    obtain ⟨_, accepted, _⟩ := first
    rcases start with ⟨work | result | msg, cursor⟩
    · simp only [script] at accepted
      split at accepted
      · assumption
      · cases accepted
    · trivial
    · trivial

private theorem shrink {start blocks last}
    (ran : Run (OpenClient.step (machine pre.devices 15)) start blocks last)
    (a : bounded start) (b : bounded last) :
    Run (OpenClient.step (writer pre)) ⟨start, a⟩ blocks ⟨last, b⟩ := by
  induction ran with
  | nil => exact .nil _
  | @cons start ops next rest last head tail shorter =>
    have c : bounded next := by
      cases tail with
      | nil => exact b
      | cons first _ => exact sourceBound pre first
    refine .cons (t := (⟨next, c⟩ : Compact)) ?_ (shorter c b)
    exact head

private theorem expand {start blocks last}
    (ran : Run (OpenClient.step (writer pre)) start blocks last) :
    Run (OpenClient.step (machine pre.devices 15)) start.val blocks last.val := by
  induction ran with
  | nil => exact .nil _
  | cons head _ smaller => exact .cons head smaller

theorem client_iff (boundary : Boundary) (before after : Compact) :
    (client pre).accepts (OpenClient.inputs boundary (before, after)) [] ↔
      Executes pre.devices 15 boundary before.val after.val := by
  rw [← compile_iff, client, OpenClient.compile_iff, OpenClient.compile_iff]
  exact ⟨fun ⟨blocks, ran, rest⟩ => ⟨blocks, expand pre ran, rest⟩,
    fun ⟨blocks, ran, rest⟩ => ⟨blocks, shrink pre ran before.property after.property, rest⟩⟩

end ZkEvm.EVM.Fixed
