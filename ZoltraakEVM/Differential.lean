import ZkEvm

/-! A finite differential check, independent of the open journal proof. -/
set_option autoImplicit false
open ZkEvm

abbrev M := Bool → Bool
abbrev Cmd := Scope.Cmd (KV.Op Bool Bool)
abbrev J := M × Journal.Book Bool Bool

def alphabet : List Cmd :=
  [.save, .restore, .release,
   .act (.read false false), .act (.read false true),
   .act (.read true false), .act (.read true true),
   .act (.write false false), .act (.write false true),
   .act (.write true false), .act (.write true true)]

def direct (s : Scope.State M) : Cmd → Option (Scope.State M)
  | .act (.read k v) => if s.now k = v then some s else none
  | .act (.write k v) => some {s with now := KV.put s.now k v}
  | .save => some ⟨s.now, s.now :: s.saved⟩
  | .restore => do
    let m :: rest := s.saved | none
    return ⟨m, rest⟩
  | .release => do
    let _ :: rest := s.saved | none
    return ⟨s.now, rest⟩

def agrees (s : Scope.State M) (j : J) : Bool :=
  let cells := fun m : M => (m false, m true)
  let views := j.2.cuts.map fun cut =>
    cells (Journal.rewind j.1 (j.2.undo.take (j.2.undo.length - cut)))
  cells s.now == cells j.1 && s.saved.map cells == views &&
    (!j.2.cuts.isEmpty || j.2.undo.isEmpty)

def compareSteps (s : Scope.State M) (j : J) : Nat → Except String Nat
  | 0 => .ok 0
  | fuel + 1 => do
    let mut count := 0
    for e in alphabet do
      count := count + 1
      match direct s e, Journal.honest j e with
      | none, none => pure ()
      | some a, some b =>
        unless agrees a b do throw s!"snapshot mismatch after {repr e}"
        count := count + (← compareSteps a b fuel)
      | _, _ => throw s!"acceptance mismatch for {repr e}"
    return count

def main : IO Unit := do
  let init : M := id
  match compareSteps ⟨init, []⟩ (init, {}) 6 with
  | .ok n => IO.println s!"Journal matched the snapshot interpreter on {n} attempted transitions."
  | .error err => throw (IO.userError err)
