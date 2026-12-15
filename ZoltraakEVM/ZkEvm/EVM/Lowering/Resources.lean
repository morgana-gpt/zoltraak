import ZkEvm.EVM
import ZkEvm.Lowering.Declared

/-! The EVM translator sees checkpoint semantics only. A service can use
the journal without changing the translator or its correctness proof. -/
set_option autoImplicit false
namespace ZkEvm.EVM.Resources
open Lowering

variable {Boundary Value Private ServicePrivate : Type}
  {crypto : Primitives} {policy : Declared.Policy Boundary Value}

abbrev Translation (crypto : Primitives) (policy : Declared.Policy Boundary Value)
    (Private : Type) :=
  Reduction (Driver.protocol (handle crypto)) (Declared.protocol policy Declared.snapshots) Private

def install (translation : Translation crypto policy Private)
    (service : Resource (Declared.protocol policy Declared.journal) ServicePrivate) :=
  translation.install (ServicePrivate := ServicePrivate)
    (by rw [← Declared.protocol_eq]; exact service)

/-- Conditional composition. Both the EVM translation and the concrete
declared-memory network are explicit arguments. -/
theorem link_iff (translation : Translation crypto policy Private)
    (service : Resource (Declared.protocol policy Declared.journal) ServicePrivate)
    (input : Input) (result : Result) (finalState : Store) :
    ((program crypto).link (install translation service)).accepts
      [⟨input.entry, result, input.store, finalState⟩] [] ↔
    ∃ fuel, run crypto fuel input = some (result, finalState) := by
  rw [IR4.link_iff]
  exact EVM.accepts_iff ..

end ZkEvm.EVM.Resources
