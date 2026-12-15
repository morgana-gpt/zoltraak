import ZkEvm.EVM.Backend.Bounds
import ZkEvm.EVM.Backend.Cache
import ZkEvm.Lowering.ScalarClient

set_option autoImplicit false
namespace ZkEvm.EVM.Backend
open Lowering Ports

def boundary (first last : Store) : InlineMemory.Boundary Bank Payload :=
  ⟨keys, by decide, encodeStore first, encodeStore last, fun bank miss => (miss (present bank)).elim⟩

variable (crypto : Primitives)

def capacity := 2 * keys.length

def Local (before : Output) (ops : List Access) (after : Output) : Prop :=
  ∃ dispatch registers history, before = .inl ⟨dispatch, registers⟩ ∧
    row (List.length history) (unitBody crypto dispatch registers) after history ∧
    ∃ raw : List Access, raw.length ≤ internalLimit ∧ Expand crypto history raw ∧ Cache.Pack raw ops

def machine (capacity : Nat) : ScalarClient.Machine Output Bank Payload where
  count := capacity + 1
  width := Fin.val
  localStep _ := Local crypto

variable (first last : Store)

abbrev transition (capacity : Nat) :=
  ScalarClient.step (machine crypto capacity) (boundary first last)

theorem step_iff {capacity : Nat} {start finish : Output} {ops : List Access} :
    transition crypto first last capacity start ops finish ↔
    ops.length ≤ capacity ∧ Local crypto start ops finish := by
  constructor
  · rintro ⟨_, tag, eq, localRun⟩
    change ops.length = tag.val at eq
    have lt : tag.val < capacity + 1 := tag.isLt
    exact ⟨by omega, localRun⟩
  · rintro ⟨fits, localRun⟩
    exact ⟨fun _ _ => present _, ⟨ops.length, Nat.lt_succ_of_le fits⟩, rfl, localRun⟩

private theorem emptyMap {a b : KV.Map Bank Payload} (run : Run KV.step a [] b) : a = b := by
  cases run
  rfl

theorem sound {capacity : Nat} {start finish blocks}
    (chain : Run (transition crypto first last capacity) start blocks finish)
    {initial finalState : Store}
    (mem : Run KV.step (encodeStore initial) blocks.flatten (encodeStore finalState)) :
    ∃ units, Run (Fault.step crypto) (start, initial) units (finish, finalState) := by
  induction chain generalizing initial with
  | nil =>
    have same := injective (emptyMap mem)
    subst finalState
    exact ⟨_, .nil _⟩
  | @cons start ops middle rest finish head _ smaller =>
    obtain ⟨_, dispatch, registers, history, rfl, checked, raw, _, expanded, packed⟩ :=
      (step_iff crypto first last).mp head
    obtain ⟨_, prefixRun, suffixRun⟩ := Run.splitAt ops rest.flatten mem
    obtain ⟨store, effects, rfl⟩ := decode crypto expanded (Cache.sound packed prefixRun)
    obtain ⟨units, tail⟩ := smaller suffixRun
    exact ⟨dispatch :: units, .cons ⟨registers, rfl, history,
      (Fault.invoke_iff ..).mpr (row_sound checked), effects⟩ tail⟩

theorem complete {start finish units} (chain : Run (Fault.step crypto) start units finish) :
      ∃ blocks, Run (transition crypto first last capacity) start.1 blocks finish.1 ∧
        Run KV.step (encodeStore start.2) blocks.flatten (encodeStore finish.2) := by
  induction chain with
  | nil => exact ⟨[], .nil _, .nil _⟩
  | @cons start dispatch middle rest finish head _ smaller =>
    obtain ⟨registers, source, history, invoked, effects⟩ := head
    obtain ⟨raw, expanded, localRun⟩ := encode crypto effects
    obtain ⟨ops, packed, accesses⟩ := Cache.complete localRun
    obtain ⟨blocks, visits, mem⟩ := smaller
    exact ⟨ops :: blocks, .cons ((step_iff crypto first last).mpr
      ⟨Cache.width packed, dispatch, registers, history, source,
        row_complete ((Fault.invoke_iff ..).mp invoked), raw, block_length invoked expanded, expanded, packed⟩) visits, accesses.append mem⟩

def compile (capacity : Nat) := ScalarClient.compile (machine crypto capacity) (boundary first last)

theorem compile_iff (input : Input) (result : Result) (finalState : Store) :
    (compile crypto input.store finalState capacity).accepts
      [(.inl input.entry, .inr result)] [] ↔
    ∃ fuel, run crypto fuel input = some (result, finalState) := by
  rw [← EVM.accepts_iff, Fault.accepts_iff]
  constructor
  · intro accepted
    obtain ⟨blocks, chain, mem⟩ := (ScalarClient.compile_iff ..).mp accepted
    exact sound crypto _ _ chain mem
  · rintro ⟨units, chain⟩
    exact (ScalarClient.compile_iff ..).mpr (complete crypto input.store finalState chain)

end ZkEvm.EVM.Backend
