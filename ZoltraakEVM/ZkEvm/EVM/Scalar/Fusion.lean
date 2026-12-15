import ZkEvm.EVM.Scalar.Engine
import ZkEvm.Lowering.OpenClient

set_option autoImplicit false
namespace ZkEvm.EVM.Scalar
open Lowering

variable (devices : Devices)

/-- One component may fuse adjacent transitions, including loop iterations.
All intermediate control states and scalar replies are local witnesses. -/
def fused : Step Control (List Access) := fun before ops after =>
  ∃ pieces, 0 < List.length pieces ∧ pieces.length ≤ 20 ∧
    Run (localStep devices) before pieces after ∧ pieces.flatten = ops

def machine (width : Nat) : ScalarClient.Machine Control Cell Value where
  count := width + 1
  width := Fin.val
  localStep _ := fused devices

def transition : Step (Control × Store) (List Access) := fun before ops after =>
  execute devices before.1 before.2 = some (after.1, after.2, ops)

theorem pair {start finish pieces} (control : Run (localStep devices) start pieces finish)
    {initial finalMap : Store} (memory : Run KV.step initial pieces.flatten finalMap) :
    Run (transition devices) (start, initial) pieces (finish, finalMap) := by
  induction control generalizing initial with
  | nil => cases memory; exact .nil _
  | @cons start ops middle rest finish first _ smaller =>
    obtain ⟨next, head, tail⟩ := Run.splitAt ops rest.flatten memory
    exact .cons (t := (middle, next)) ((execute_iff ..).mpr ⟨first, head⟩) (smaller tail)

theorem separate {start finish pieces} (run : Run (transition devices) start pieces finish) :
    Run (localStep devices) start.1 pieces finish.1 ∧
    Run KV.step start.2 pieces.flatten finish.2 := by
  induction run with
  | nil => exact ⟨.nil _, .nil _⟩
  | cons first _ smaller =>
    obtain ⟨control, memory⟩ := (execute_iff ..).mp first
    exact ⟨.cons control smaller.1, memory.append smaller.2⟩

theorem unpack {width : Nat} {start finish blocks}
    (visits : Run (OpenClient.step (machine devices width)) start blocks finish) :
    ∃ pieces, Run (localStep devices) start pieces finish ∧ pieces.flatten = blocks.flatten ∧
      ∀ ops ∈ pieces, List.length ops ≤ width := by
  induction visits with
  | nil => exact ⟨[], .nil _, rfl, by simp⟩
  | @cons start ops middle rest finish first _ smaller =>
    obtain ⟨tag, fits, pieces, _, _, localRun, rfl⟩ := first
    obtain ⟨tail, chain, equal, bound⟩ := smaller
    refine ⟨pieces ++ tail, localRun.append chain, by simp [equal], ?_⟩
    intro block member
    rcases List.mem_append.mp member with head | later
    · obtain ⟨before, after, rfl⟩ := List.mem_iff_append.mp head
      change _ = tag.val at fits
      have lt : tag.val < width + 1 := tag.isLt
      simp only [List.flatten_append, List.flatten_cons, List.length_append] at fits
      omega
    · exact bound _ later

theorem pack {width : Nat} {start finish pieces}
    (run : Run (localStep devices) start pieces finish)
    (fits : ∀ ops ∈ pieces, List.length ops ≤ width) :
    Run (OpenClient.step (machine devices width)) start pieces finish := by
  induction run with
  | nil => exact .nil _
  | @cons start ops middle rest finish first _ smaller =>
    obtain ⟨bound, tail⟩ := List.forall_mem_cons.mp fits
    exact .cons ⟨⟨ops.length, Nat.lt_succ_of_le bound⟩, rfl, [ops], by simp, by simp,
      .cons first (.nil _), by simp⟩ (smaller tail)

abbrev Boundary := InlineMemory.Boundary Cell Value

def Executes (width : Nat) (boundary : Boundary) (before after : Control) : Prop :=
  ∃ pieces, Run (transition devices) (before, boundary.initial) pieces (after, boundary.finalMap) ∧
    InlineMemory.covered boundary pieces.flatten ∧ ∀ ops ∈ pieces, List.length ops ≤ width

theorem compile_iff (width : Nat) (boundary : Boundary) (before after : Control) :
    (OpenClient.compile (machine devices width)).accepts
      (OpenClient.inputs boundary (before, after)) [] ↔ Executes devices width boundary before after := by
  rw [OpenClient.compile_iff]
  constructor
  · rintro ⟨blocks, visits, cover, memory⟩
    obtain ⟨pieces, run, equal, bounds⟩ := unpack devices visits
    rw [← equal] at cover memory
    exact ⟨pieces, pair devices run memory, cover, bounds⟩
  · rintro ⟨pieces, run, cover, bounds⟩
    obtain ⟨chain, memory⟩ := separate devices run
    exact ⟨pieces, pack devices chain bounds, cover, memory⟩

def initial (hot : Hot) (cursor : Cursor) : Control := (.busy {hot}, cursor)
def terminal (result : Result) (cursor : Cursor) : Control := (.halted result, cursor)

end ZkEvm.EVM.Scalar
