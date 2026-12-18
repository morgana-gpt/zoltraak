import Lean

/-! Canonical schema-v2 source for the experimental word protocol.
Words and results have names and documented roles. Affine terms are genuine
F64 coefficients in the polynomial basis; integer addition is an explicit
operation. There is no Boolean-netlist compatibility path in this source.
Compilation may add unnamed inverse, comparison or discarded-carry words.
These are not declared source results and cannot be referenced.
-/
set_option autoImplicit false
namespace ZkEvm.WordDsl
open Lean

structure NamedWord where
  name : String
  role : String
  deriving ToJson, FromJson

structure Term where
  register : String
  coefficient : Nat
  deriving ToJson, FromJson

structure Expr where
  constant : Nat := 0
  terms : Array Term := #[]
  deriving ToJson, FromJson

def Expr.word (name : String) : Expr := ⟨0, #[⟨name, 1⟩]⟩
def Expr.literal (value : Nat) : Expr := ⟨value, #[]⟩

/-- Normalize XOR coefficients and sort names for the canonical exporter. -/
def Expr.xor (first second : Expr) : Expr := Id.run do
  let mut terms : Std.HashMap String Nat := {}
  for term in first.terms ++ second.terms do
    terms := terms.insert term.register (Nat.xor (terms[term.register]?.getD 0) term.coefficient)
  let entries := terms.toArray.filter (fun entry => entry.2 != 0)
  return ⟨Nat.xor first.constant second.constant,
    (entries.qsort (fun a b => a.1 < b.1)).map (fun entry => ⟨entry.1, entry.2⟩)⟩

/-- Public coefficient arithmetic only. The modulus is X^64+X^4+X^3+X+1. -/
def coefficientMultiply (first second : Nat) : Nat := Id.run do
  let wordMask := 2 ^ 64 - 1
  let mut left := first % 2 ^ 64
  let mut right := second % 2 ^ 64
  let mut result := 0
  for _ in [:64] do
    if right % 2 = 1 then result := Nat.xor result left
    let high := left / 2 ^ 63
    left := Nat.land (Nat.shiftLeft left 1) wordMask
    if high = 1 then left := Nat.xor left 0x1b
    right := right / 2
  return result

/-- X^-1 = X^63+X^3+X^2+1 in the pinned polynomial basis. -/
def inverseBasisPower (power : Nat) : Nat :=
  (List.range power).foldl (fun value _ => coefficientMultiply value 0x800000000000000d) 1

def Expr.scale (value : Expr) (coefficient : Nat) : Expr :=
  ⟨coefficientMultiply value.constant coefficient,
    (value.terms.map fun term => ⟨term.register, coefficientMultiply term.coefficient coefficient⟩)
      |>.filter (fun term => term.coefficient != 0)⟩

inductive Direction where
  | left | right
  deriving ToJson, FromJson

inductive MaskKind where
  | lowPrefix | leftRetained
  deriving ToJson, FromJson

inductive Operation where
  | fieldMul (left right : Expr)
  | and64 (left right : Expr)
  /-- Canonical whole-word 0/1 flag, with one unnamed inverse witness. -/
  | isZero64 (value : Expr)
  /-- Unsigned comparison of equally sized little-endian limb arrays.
  The canonical 0/1 result is certified using unnamed difference limbs. -/
  | lessThan (left right : Array Expr)
  | add64 (left right : Expr) (carryOut : Option Bool)
  | sub64 (left right : Expr) (borrowOut : Option Bool)
  | addChain (left right : Array Expr) (subtract : Bool)
  | narrowMul21 (left right : Expr)
  | mask64 (amount : Expr) (kind : MaskKind)
  | slice (value : Expr) (first width : Nat)
  | fixedShift (value : Expr) (amount : Nat) (direction : Direction)
  /-- Results are explicitly named [shifted result, mask, conjunction]. -/
  | shift64 (value amount : Expr) (direction : Direction)
  /-- One shared mask for adjacent little-endian words. Results are shifted
  words, the mask, retained words, and optionally the retained boundary fill. -/
  | shiftChain64 (values : Array Expr) (amount : Expr) (direction : Direction) (fill : Option Expr)
  | codeByte (code : Array Expr) (index : Expr)
  /-- Twenty-five named output lanes. The compiler also commits twenty-five
  unnamed midpoint lanes for the specialized two-half Keccak protocol. -/
  | keccakF (input : Array Expr)
  /-- A separately keyed BE lane interface to the same native permutation.
  All input/output/hidden midpoint words reverse bytes within each lane;
  lane order is unchanged. It never adds a runtime byte-order flag. -/
  | keccakFBE (input : Array Expr)
  deriving ToJson, FromJson

structure Instruction where
  results : Array NamedWord
  operation : Operation
  deriving ToJson, FromJson

/-- Author a semantic variable shift with explicit auxiliary register names.
The mask and conjunction enter the committed component frame; its derived
field power is only a port expression. The amount must be below 64.
-/
def Instruction.shift64 (result mask conjunction : NamedWord)
    (value amount : Expr) (direction : Direction) : Instruction :=
  ⟨#[result, mask, conjunction], .shift64 value amount direction⟩

inductive Assertion where
  | and64 (left right product : Expr)
  | fieldMul (left right product : Expr)
  | range (value : Expr) (bits : Nat)
  | equal (left right : Expr)
  deriving ToJson, FromJson

structure NamedOutput where
  name : String
  role : String
  value : Expr
  deriving ToJson, FromJson

structure Call where
  callee : String
  arguments : Array Expr
  results : Array Expr
  deriving ToJson, FromJson

/-- Explicit logical argument projection; several source conformations may
implement the same callable name. Physical advice is excluded unless named. -/
structure Callable where
  name : String
  arguments : Array Expr
  deriving ToJson, FromJson

structure Source where
  schemaVersion : Nat := 2
  name : String
  inputs : Array NamedWord
  instructions : Array Instruction
  assertions : Array Assertion
  outputs : Array NamedOutput
  sends : Array (Array Expr)
  receives : Array (Array Expr)
  callable : Option Callable := none
  calls : Array Call := #[]
  returns : Array Expr := #[]
  deriving ToJson, FromJson

end ZkEvm.WordDsl
