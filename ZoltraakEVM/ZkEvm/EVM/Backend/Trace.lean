import ZkEvm.Lowering.DeclaredMemory
import ZkEvm.EVM.Backend.Correct
import ZkEvm.EVM.Lowering.Shared

set_option autoImplicit false
namespace ZkEvm.EVM.Backend
open Lowering
variable (crypto : Primitives)

abbrev Event := Sigma Reply
abbrev Effects (crypto : Primitives) := Script.step (Driver.handler (handle crypto))

inductive Expand : List Event → List Access → Prop
  | nil : Expand [] []
  | cons {command : Command} {reply : Reply command} {events head rest} :
      Action.Emits (expand crypto command) reply head → Expand events rest →
      Expand (⟨command, reply⟩ :: events) (head ++ rest)

theorem decode {events ops} (expansion : Expand crypto events ops)
    {store : Store} {last : KV.Map Bank Payload}
    (accesses : Run KV.step (encodeStore store) ops last) :
    ∃ after, Run (Effects crypto) store events after ∧ encodeStore after = last := by
  induction expansion generalizing store with
  | nil => cases accesses; exact ⟨_, .nil _, rfl⟩
  | @cons command reply events head rest emitted _ smaller =>
    obtain ⟨middle, prefixRun, suffixRun⟩ := Run.splitAt head rest accesses
    obtain ⟨answer, rfl⟩ := Action.sound emitted prefixRun
    rw [expand_eq] at answer suffixRun
    obtain ⟨after, ran, same⟩ := smaller suffixRun
    refine ⟨after, .cons ?_ ran, same⟩
    change some (handle crypto command store) = some (reply, _)
    rw [← answer]

theorem encode {events} {store after : Store} (effects : Run (Effects crypto) store events after) :
    ∃ ops, Expand crypto events ops ∧ Run KV.step (encodeStore store) ops (encodeStore after) := by
  induction effects with
  | nil => exact ⟨_, .nil, .nil _⟩
  | @cons store event middle events after first _ smaller =>
    obtain ⟨command, reply⟩ := event
    obtain ⟨head, emitted, prefixRun⟩ := Action.complete (expand crypto command) store
    have same : handle crypto command store = (reply, middle) := Option.some.inj first
    rw [expand_eq, same] at emitted prefixRun
    obtain ⟨rest, expanded, suffixRun⟩ := smaller
    exact ⟨_, .cons emitted expanded, prefixRun.append suffixRun⟩

theorem trace_iff (events : List Event) (store after : Store) :
    Run (Effects crypto) store events after ↔
    ∃ ops, Expand crypto events ops ∧ Run KV.step (encodeStore store) ops (encodeStore after) := by
  refine ⟨encode crypto, ?_⟩
  rintro ⟨ops, expansion, run⟩
  obtain ⟨_, effects, equal⟩ := decode crypto expansion run
  exact injective equal ▸ effects

end ZkEvm.EVM.Backend
