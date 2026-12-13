import ZkEvm.Tagged
import ZkEvm.StackRam

/-! Lower whole resource histories to channels. A family tag is fixed by
the compiler and the stream is fixed by the caller's projection. -/
set_option autoImplicit false
namespace ZkEvm.Tagged
open Evm MemoryBus

variable {K V W : Type} [DecidableEq K]

def ramlet (zero : W) (ops : List (KV.Op Nat W)) : Channel (Token Nat W) :=
  fun p => ∃ stop, cellsChannel (fun _ => zero) ops stop p

theorem ramlet_iff (zero : W) (ops : List (KV.Op Nat W)) :
    accepts (ramlet zero ops) ↔ ∃ stop, Run KV.step (fun _ => zero) ops stop := by
  constructor
  · rintro ⟨p,⟨stop,h⟩,eq⟩
    exact ⟨stop,(cells_iff _ _ _).mp ⟨p,h,eq⟩⟩
  · rintro ⟨stop,h⟩
    obtain ⟨p,ok,eq⟩ := (cells_iff _ _ _).mpr h
    exact ⟨p,⟨stop,ok⟩,eq⟩

/-- The stack height and window bounds are local constraints. The emitted
words go directly into the shared permutation under the stack tag. -/
def stacklet (es : List Stack.Op) : Channel (Token Nat Word) :=
  fun p => ∃ h ops, History.Emits StackRam.emit 0 es ops h ∧ ramlet 0 ops p

theorem stacklet_iff (es : List Stack.Op) :
    accepts (stacklet es) ↔ ∃ stop, Run Stack.step Stack.init es stop := by
  rw [StackRam.correct]
  constructor
  · rintro ⟨p,⟨h,ops,emit,ok⟩,eq⟩
    obtain ⟨stop,run⟩ := (ramlet_iff _ _).mp ⟨p,ok,eq⟩
    exact ⟨h,ops,stop,emit,(Offline.faithful _ _ _).mp run⟩
  · rintro ⟨h,ops,stop,emit,ok⟩
    obtain ⟨p,valid,eq⟩ := (ramlet_iff _ _).mpr ⟨stop,(Offline.faithful _ _ _).mpr ok⟩
    exact ⟨p,⟨h,ops,emit,valid⟩,eq⟩

/-- Three independently typed histories, one permutation. Repeat 'combine'
per logical identifier or include the identifier in the cell key. -/
theorem resources_iff (start stop : KV.Map K V) (kv : List (KV.Op K V))
    (zero : W) (ram : List (KV.Op Nat W)) (stack : List Stack.Op) :
    accepts (combine (cellsChannel start kv stop) (combine (ramlet zero ram) (stacklet stack))) ↔
      Run KV.step start kv stop ∧
      (∃ t, Run KV.step (fun _ => zero) ram t) ∧
      (∃ t, Run Stack.step Stack.init stack t) := by
  rw [combine_iff,combine_iff,cells_iff,ramlet_iff,stacklet_iff]

end ZkEvm.Tagged
