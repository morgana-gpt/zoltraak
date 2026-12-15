import ZkEvm.Circuit.Primitives

/-! Small explicit circuits for scalar bookkeeping. A scalar occupies one
64-bit port word; its arithmetic width can be smaller than that carrier.
The caller checks that operands fit any width below 64. -/
set_option autoImplicit false
namespace ZkEvm.Circuit
open Std.Tactic.BVDecide

def zeroExtend {n} (value : BVExpr n) (extra : Nat) : BVExpr (extra + n) :=
  .append (.const 0) value rfl

/-- A ripple adder with affine sum bits and one product per carry.
The final carry is discarded by callers that need modular addition. -/
def rippleAdd {width : Nat} (left right : BVExpr width)
    (initialCarry : BVExpr 1 := .const 0) : BVExpr width × BVExpr 1 := Id.run do
  let mut result : BVExpr width := .const 0
  let mut carryBit := initialCarry
  for index in List.range width do
    let leftBit : BVExpr 1 := .extract index 1 left
    let rightBit : BVExpr 1 := .extract index 1 right
    let pairXor := BVExpr.bin leftBit .xor rightBit
    let resultBit := BVExpr.bin pairXor .xor carryBit
    result := .bin result .xor (.un (.rotateLeft index) (.extract 0 width resultBit))
    carryBit := .bin leftBit .xor
      (.bin pairXor .and (.bin leftBit .xor carryBit))
  return (result,carryBit)

def rippleSubtract {width : Nat} (left right : BVExpr width) : BVExpr width :=
  (rippleAdd left (.un .not right) (.const 1)).1

/-- Direct unsigned comparison with one Boolean product per carry. -/
def unsignedLess {width : Nat} (left right : BVExpr width) : BVExpr 1 := Id.run do
  let mut carryBit : BVExpr 1 := .const 1
  for index in List.range width do
    let leftBit : BVExpr 1 := .extract index 1 left
    let rightBit := BVExpr.un .not (.extract index 1 right)
    carryBit := .bin leftBit .xor
      (.bin (.bin leftBit .xor rightBit) .and (.bin leftBit .xor carryBit))
  return .un .not carryBit

/-- Subtract the low `width` bits and return the low difference and the
borrow bit. Only widths 0–64 are used. Each carry uses one Boolean product.
The result is zero extended into its 64-bit carrier. -/
def subtractLowBits (width : Nat) (left right : BVExpr 64) : BVExpr 64 × BVExpr 1 := Id.run do
  let mut difference : BVExpr 64 := .const 0
  let mut carryBit : BVExpr 1 := .const 1
  for index in List.range width do
    let leftBit : BVExpr 1 := .extract index 1 left
    let rightBit := BVExpr.un .not (.extract index 1 right)
    let pairXor := BVExpr.bin leftBit .xor rightBit
    let resultBit := BVExpr.bin pairXor .xor carryBit
    difference := .bin difference .xor (.shiftLeft (zeroExtend resultBit 63)
      (.const (.ofNat 64 index)))
    carryBit := .bin leftBit .xor
      (.bin pairXor .and (.bin leftBit .xor carryBit))
  return (difference,.un .not carryBit)

def scalarLess (left right : BVExpr 64) : BVExpr 1 :=
  unsignedLess left right

def scalarSubtract (left right : BVExpr 64) : BVExpr 64 :=
  (subtractLowBits 64 left right).1

/-- An active read at `clock` requires its previous timestamp to be
strictly smaller, so no subtraction of one is needed. -/
def timestampGuard (previous clock : BVExpr 64) : BVExpr 64 :=
  zeroExtend (.un .not (scalarLess previous clock)) 63

/-- An OR reduction, with no negation-by-subtraction construction. -/
def anyBit {width : Nat} (value : BVExpr width) : BVExpr 1 :=
  (List.range width).foldl (fun result index => .bin result .or (.extract index 1 value)) (.const 0)

end ZkEvm.Circuit
