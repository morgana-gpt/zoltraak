import ZkEvm.EVM.Scalar.Engine
import ZkEvm.Lowering.OpenClient
import ZkEvm.Lowering.Exchange

set_option autoImplicit false
namespace ZkEvm.EVM.Scalar
open Lowering

variable (devices : Devices)

/-- One component may fuse adjacent transitions, including loop iterations.
All intermediate control states and scalar replies are local witnesses. -/
def fused (width : Nat) : Step Control (List Access) := fun before ops after =>
  ∃ pieces, 0 < List.length pieces ∧ pieces.length ≤ 20 ∧
    (∀ piece ∈ pieces, List.length piece ≤ width) ∧
    Run (localStep devices) before pieces after ∧ MemoryBus.Pack pieces.flatten ops

def machine (width : Nat) : ScalarClient.Machine Control Cell Value where
  count := width + 1
  width := Fin.val
  localStep _ := fused devices width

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

abbrev Boundary := InlineMemory.Boundary Cell Value

private theorem covered_append (boundary : Boundary) (head tail : List Access) :
    InlineMemory.covered boundary (head ++ tail) ↔
    InlineMemory.covered boundary head ∧ InlineMemory.covered boundary tail := by
  exact List.forall_mem_append

theorem unpack {width : Nat} {start finish blocks initial last} {boundary : Boundary}
    (visits : Run (OpenClient.step (machine devices width)) start blocks finish)
    (cover : InlineMemory.covered boundary blocks.flatten)
    (memory : Run KV.step initial blocks.flatten last) :
    ∃ pieces, Run (localStep devices) start pieces finish ∧
      Run KV.step initial pieces.flatten last ∧ InlineMemory.covered boundary pieces.flatten ∧
      ∀ ops ∈ pieces, List.length ops ≤ width := by
  induction visits generalizing initial with
  | nil => exact ⟨[], .nil _, memory, cover, by simp⟩
  | @cons start ports middle rest finish first _ smaller =>
    obtain ⟨_, _, pieces, _, _, fits, control, compact⟩ := first
    obtain ⟨_, head, later⟩ := Run.splitAt ports rest.flatten memory
    obtain ⟨declared, remaining⟩ := (covered_append ..).mp cover
    obtain ⟨tail, chain, replay, supported, bound⟩ := smaller remaining later
    refine ⟨pieces ++ tail, control.append chain, ?_, ?_, ?_⟩
    · rw [List.flatten_append]
      exact (compact.sound head).append replay
    · rw [List.flatten_append, covered_append]
      exact ⟨(compact.coverage (· ∈ boundary.keys)).mp declared, supported⟩
    · exact List.forall_mem_append.mpr ⟨fits, bound⟩

theorem pack {width : Nat} {start finish pieces initial last} {boundary : Boundary}
    (run : Run (localStep devices) start pieces finish)
    (memory : Run KV.step initial pieces.flatten last)
    (cover : InlineMemory.covered boundary pieces.flatten)
    (fits : ∀ ops ∈ pieces, List.length ops ≤ width) :
    ∃ blocks, Run (OpenClient.step (machine devices width)) start blocks finish ∧
      InlineMemory.covered boundary blocks.flatten ∧ Run KV.step initial blocks.flatten last := by
  induction run generalizing initial with
  | nil => exact ⟨[], .nil _, cover, memory⟩
  | @cons start ops middle rest finish first _ smaller =>
    obtain ⟨bound, tail⟩ := List.forall_mem_cons.mp fits
    obtain ⟨_, head, later⟩ := Run.splitAt ops rest.flatten memory
    obtain ⟨declared, remaining⟩ := (covered_append ..).mp cover
    obtain ⟨ports, compact, issued⟩ := MemoryBus.Pack.complete head
    obtain ⟨blocks, visits, supported, replay⟩ := smaller later remaining tail
    have short := Nat.le_trans compact.width bound
    refine ⟨ports :: blocks, .cons ⟨⟨ports.length, Nat.lt_succ_of_le short⟩, rfl, [ops],
      by simp, by simp, by simpa using bound, .cons first (.nil _), ?_⟩ visits, ?_, issued.append replay⟩
    · simpa using compact
    · exact (covered_append ..).mpr ⟨(compact.coverage (· ∈ boundary.keys)).mpr declared, supported⟩

def Executes (width : Nat) (boundary : Boundary) (before after : Control) : Prop :=
  ∃ pieces, Run (transition devices) (before, boundary.initial) pieces (after, boundary.finalMap) ∧
    InlineMemory.covered boundary pieces.flatten ∧ ∀ ops ∈ pieces, List.length ops ≤ width

theorem compile_iff (width : Nat) (boundary : Boundary) (before after : Control) :
    (OpenClient.compile (machine devices width)).accepts
      (OpenClient.inputs boundary (before, after)) [] ↔ Executes devices width boundary before after := by
  rw [OpenClient.compile_iff]
  constructor
  · rintro ⟨blocks, visits, cover, memory⟩
    obtain ⟨pieces, run, replay, supported, bounds⟩ := unpack devices visits cover memory
    exact ⟨pieces, pair devices run replay, supported, bounds⟩
  · rintro ⟨pieces, run, cover, bounds⟩
    obtain ⟨chain, memory⟩ := separate devices run
    exact pack devices chain memory cover bounds

def initial (hot : Hot) (cursor : Cursor) : Control := (.busy {hot}, cursor)
def terminal (result : Result) (cursor : Cursor) : Control := (.halted result, cursor)

end ZkEvm.EVM.Scalar
