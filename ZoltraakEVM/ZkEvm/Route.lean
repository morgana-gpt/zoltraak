import ZkEvm.Machine

/-! The opcode-facing API only names the current frame. The manager authenticates
    each low-level frame ID. A local proof binds the environment and operands. -/
set_option autoImplicit false
namespace ZkEvm.Evm
open Context
variable {X K D : Type}

structure Site where
  frame : Nat
  env : Env
  deriving Repr, DecidableEq

namespace Site
def stack (s : Site) (op : Stack.Op) : Machine.Wire K X := .act s.frame (.stack op)
def memory (s : Site) (op : Memory.Op) : Machine.Wire K X := .act s.frame (.memory op)
def access (s : Site) (a : Access) : Option (Machine.Wire K X) :=
  (storage s.env a).map fun op => .act s.frame (.storage op)
def load (s : Site) (area : Area) (slot val : Word) : Machine.Wire K X :=
  .act s.frame (.storage (.read ⟨area,s.env.owner,slot⟩ val))

theorem load_ok (s : Site) (area : Area) (k v : Word) :
    s.access (.load area k v) = some (s.load (K := K) (X := X) area k v) := rfl

theorem static (s : Site) (h : s.env.isStatic = true) (area : Area) (k v : Word) :
    s.access (K := K) (X := X) (.store area k v) = none := by simp [access, storage, h]

/-- Execute after caller-side checks. The control manager checks the candidate
    ID against its next unused ID. The saved environment comes from the site. -/
def call (s : Site) (fresh : Nat) (kind : Kind) (target code : Address) (amount : Word)
    (caller : D) (outAt outSize : Nat) : Site × Machine.Wire (Saved D) X :=
  (⟨fresh, child s.env kind target code amount⟩,
    .enter s.frame fresh ⟨s.env, caller, outAt, outSize⟩)

theorem delegate_owner (s : Site) (fresh : Nat) (target code : Address) (amount : Word)
    (caller : D) (a n : Nat) :
    (s.call (X := X) fresh .delegateCall target code amount caller a n).1.env.owner =
      s.env.owner := rfl

/-- The saved continuation and parent are hints checked by the leave event.
    The caller gets the complete returndata buffer alongside the bounded copy. -/
def finish (s : Site) (parent : Nat) (k : Saved D) (r : Result) :
    Site × D × Reply × List (Machine.Wire (Saved D) X) :=
  let next : Site := ⟨parent, k.env⟩
  let out := reply k r
  let writes := if out.copy.isEmpty then [] else [next.memory (.write out.copyAt out.copy)]
  (next, k.caller, out, .leave s.frame parent k r.status :: writes)

theorem fault (s : Site) (p : Nat) (k : Saved D) :
    (s.finish (X := X) p k .fault).2.2.2 = [.leave s.frame p k .fault] := rfl
end Site
end ZkEvm.Evm
