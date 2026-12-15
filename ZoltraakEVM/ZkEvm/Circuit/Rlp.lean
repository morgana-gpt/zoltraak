import ZkEvm.Circuit.Journal

/-! RLP headers for Ethereum trie nodes. Length arithmetic uses ten
bits. Each conformation checks a prefix class and canonical length.
A node worker supplies the bytes through its immutable memory ports. -/
set_option autoImplicit false
namespace ZkEvm.Circuit
open Std.Tactic.BVDecide

inductive RlpKind where
  | single | dataShort | dataLong1 | dataLong2
  | listShort | listLong1 | listLong2
  deriving Repr

def RlpKind.name : RlpKind → String
  | .single => "single"
  | .dataShort => "data_short"
  | .dataLong1 => "data_long1"
  | .dataLong2 => "data_long2"
  | .listShort => "list_short"
  | .listLong1 => "list_long1"
  | .listLong2 => "list_long2"

def small (n : Nat) : BVExpr 10 := .const (.ofNat 10 n)
def smallVar (i : Nat) : BVExpr 10 := .extract 0 10 (.var i : BVExpr 64)
def smallBorrow (a b : BVExpr 10) : BVExpr 64 :=
  zeroExtend (.extract 10 1 (sub (zeroExtend a 1) (zeroExtend b 1))) 63

def rlpHeader (kind : RlpKind) : Except String NamedCircuit := do
  let prefixByte := smallVar 0
  let byte1 := smallVar 1
  let byte2 := smallVar 2
  let remaining := smallVar 3
  let list := match kind with
    | .listShort | .listLong1 | .listLong2 => true
    | _ => false
  let (payload, header, specific) := match kind with
    | .single => (small 1, 0, [smallBorrow (small 127) prefixByte])
    | .dataShort | .listShort =>
      let base := if list then 192 else 128
      let length := sub prefixByte (small base)
      let one := BVExpr.un .not (nonzero64 (zeroExtend (.bin length .xor (small 1)) 54))
      let canonical := if list then [] else [
        BVExpr.bin (smallBorrow byte1 (small 128)) .and (bitMask one)]
      (length, 1, [smallBorrow prefixByte (small base),
        smallBorrow (small (base + 55)) prefixByte] ++ canonical)
    | .dataLong1 | .listLong1 =>
      (byte1, 2, [zeroExtend (.bin prefixByte .xor (small (if list then 248 else 184))) 54,
        smallBorrow byte1 (small 56)])
    | .dataLong2 | .listLong2 =>
      let length := BVExpr.bin (.shiftLeft byte1 (.const (8 : BitVec 8))) .or byte2
      (length, 3, [zeroExtend (.bin prefixByte .xor (small (if list then 249 else 185))) 54,
        smallBorrow byte1 (small 1), smallBorrow (small 2) byte1])
  let consumed := BVExpr.bin payload .add (small header)
  let ordinary := [zeroExtend payload 54, scalarConstant header, zeroExtend consumed 54, scalarConstant (if list then 1 else 0)]
  let guards := specific ++ [
    smallBorrow (small 532) remaining, smallBorrow remaining consumed]
  let ⟨_, expr⟩ := packWords (ordinary ++ guards)
  let circuit ← lower #[64,64,64,64] expr
  let bytes := (Array.range 3).flatMap fun word => (Array.range 56).map (fun bit => word * 64 + 8 + bit)
  return {
    name := s!"rlp_{kind.name}"
    circuit
    zeroInputs := bytes ++ (Array.range 54).map (· + 3 * 64 + 10)
    zeroOutputs := (Array.range (64 * guards.length)).map (· + 64 * ordinary.length) }

def trieComponents : Except String (Array NamedCircuit) := do
  let mut result ← resourceComponents
  for kind in [RlpKind.single, .dataShort, .dataLong1, .dataLong2, .listShort, .listLong1, .listLong2] do
    result := result.push (← rlpHeader kind)
  return result

end ZkEvm.Circuit
