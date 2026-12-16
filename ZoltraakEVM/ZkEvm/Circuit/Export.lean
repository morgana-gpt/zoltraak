import ZkEvm.Circuit.OpcodeNames
import Std.Tactic.BVDecide.Bitblast.BVExpr.Circuit.Lemmas.Expr

/-! Actual Boolean circuits from the standard library's verified bitblaster.
Every exported instruction is a constant, XOR or AND on earlier wires. -/
set_option autoImplicit false
namespace ZkEvm.Circuit
open Lean Std.Sat Std.Tactic.BVDecide

inductive Gate where
  | constant (value : Bool)
  | xor (left right : Nat)
  | and (left right : Nat)
  deriving ToJson, FromJson

structure Netlist where
  inputBits : Nat
  gates : Array Gate
  outputs : Array Nat
  deriving ToJson, FromJson

def build {w} (expr : BVExpr w) : AIG.RefVecEntry BVBit w :=
  (BVExpr.bitblast (AIG.empty) ⟨expr, .empty⟩).result.val

/-- This is the bitblaster's correctness theorem specialized to a fresh
circuit. It applies to every expression and every input assignment. -/
theorem build_correct {w} (expr : BVExpr w) (assign : BVExpr.Assignment) (i : Fin w) :
    AIG.denote assign.toAIGAssignment
      ⟨(build expr).aig, (build expr).vec.get i.val i.isLt⟩ =
      (expr.eval assign).getLsbD i.val :=
  BVExpr.denote_bitblast _ _ _ (by
    intro key found
    simp [BVExpr.Cache.empty] at found) _ _

private def appendGate (inputs : Nat) (gate : Gate) : StateM (Array Gate) Nat := do
  let gates ← get
  set (gates.push gate)
  return inputs + gates.size

private def inverted (inputs : Nat) (ref : Nat) (invert : Bool) :
    StateM (Array Gate) Nat := do
  if !invert then return ref
  let one ← appendGate inputs (.constant true)
  appendGate inputs (.xor ref one)

/-- Recognize the standard AIG encoding of XOR. The backend has affine
XOR wiring, so retaining its three AND nodes would waste constraints. -/
def xorInputs (decls : Array (AIG.Decl BVBit)) (left right : AIG.Fanin) :
    Option (AIG.Fanin × AIG.Fanin) := do
  unless left.invert && right.invert do none
  let .gate a b ← decls[left.gate]? | none
  let .gate c d ← decls[right.gate]? | none
  if a.gate == c.gate && b.gate == d.gate &&
      a.invert != c.invert && b.invert != d.invert then some (a,b)
  else if a.gate == d.gate && b.gate == c.gate &&
      a.invert != d.invert && b.invert != c.invert then some (a,b)
  else none

def muxInputs (decls : Array (AIG.Decl BVBit)) (left right : AIG.Fanin) :
    Option (AIG.Fanin × AIG.Fanin × AIG.Fanin) := do
  unless left.invert && right.invert do none
  let .gate a b ← decls[left.gate]? | none
  let .gate c d ← decls[right.gate]? | none
  for (s,x,t,y) in [(a,b,c,d),(a,b,d,c),(b,a,c,d),(b,a,d,c)] do
    if s.gate == t.gate && s.invert != t.invert then return (s,x,y)
  none

theorem mux_rule (d a b : Bool) :
    (!(d && a) && !(!d && b)) = !(b ^^ (d && (a ^^ b))) := by
  cases d <;> cases a <;> cases b <;> decide

theorem xor_rule (a b : Bool) : (!(a && b) && !(!a && !b)) = (a ^^ b) := by
  cases a <;> cases b <;> decide

/-- The input layout gives the bit width of each variable, in order.
Forward references, wrong variable widths and missing inputs reject export. -/
def lower {w} (widths : Array Nat) (expr : BVExpr w) : Except String Netlist := do
  let result := build expr
  let inputs := widths.foldl (· + ·) 0
  let mut refs : Array Nat := #[]
  let mut gates : Array Gate := #[]
  for decl in result.aig.decls do
    let ref ← match decl with
      | .false =>
        let (ref, next) := (appendGate inputs (.constant false)).run gates
        gates := next
        pure ref
      | .atom bit => do
        unless widths[bit.var]? = some bit.w do throw "variable width or input layout"
        pure ((widths.take bit.var).foldl (· + ·) 0 + bit.idx.val)
      | .gate a b => do
        let operands := xorInputs result.aig.decls a b
        let mux := if operands.isNone then muxInputs result.aig.decls a b else none
        if let some (selector,left,right) := mux then
          let some sRef := refs[selector.gate]? | throw "mux selector"
          let some lRef := refs[left.gate]? | throw "mux left"
          let some rRef := refs[right.gate]? | throw "mux right"
          let (sRef, next) := (inverted inputs sRef selector.invert).run gates
          let (lRef, next) := (inverted inputs lRef left.invert).run next
          let (rRef, next) := (inverted inputs rRef right.invert).run next
          let (difference, next) := (appendGate inputs (.xor lRef rRef)).run next
          let (masked, next) := (appendGate inputs (.and sRef difference)).run next
          let (selected, next) := (appendGate inputs (.xor rRef masked)).run next
          let (ref, next) := (inverted inputs selected true).run next
          gates := next
          pure ref
        else
          let (a,b) := operands.getD (a,b)
          let some aRef := refs[a.gate]? | throw "forward AIG reference"
          let some bRef := refs[b.gate]? | throw "forward AIG reference"
          let (aRef, next) := (inverted inputs aRef a.invert).run gates
          let (bRef, next) := (inverted inputs bRef b.invert).run next
          let gate := if operands.isSome then Gate.xor aRef bRef else .and aRef bRef
          let (ref, next) := (appendGate inputs gate).run next
          gates := next
          pure ref
    refs := refs.push ref
  let mut outputs := #[]
  for i in List.finRange w do
    let ref := result.vec.refs[i.val]
    let some index := refs[ref.gate]? | throw "AIG output reference"
    let (index, next) := (inverted inputs index ref.invert).run gates
    gates := next
    outputs := outputs.push index
  return ⟨inputs, gates, outputs⟩

inductive PortWord where
  | input (word : Nat)
  | output (word : Nat)
  | constant (word : Nat)
  | select (selector : Nat) (yes no : PortWord)
  deriving ToJson, FromJson

structure CircuitCall where
  callee : String
  arguments : Array PortWord
  results : Array PortWord
  deriving ToJson, FromJson

structure NamedCircuit where
  name : String
  circuit : Netlist
  zeroInputs : Array Nat := #[]
  zeroOutputs : Array Nat := #[]
  sends : Array (Array PortWord) := #[]
  receives : Array (Array PortWord) := #[]
  calls : Array CircuitCall := #[]
  /-- An explicit return prefix omits internal guard outputs from call
  receipts. The default returns every output for a pure circuit and no
  ordinary results for a worker with resource ports. -/
  returns : Option Nat := none
  deriving ToJson, FromJson

end ZkEvm.Circuit
