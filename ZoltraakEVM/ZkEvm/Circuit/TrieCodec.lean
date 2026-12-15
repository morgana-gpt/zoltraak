import ZkEvm.Circuit.Rlp

/-! Pure Ethereum trie payload codecs. Encoded bytes occupy little-endian
64-bit carriers; values and left-aligned nibble paths use EVM word limbs.
Integer and compact-path validation are independent of node traversal. -/
set_option autoImplicit false
namespace ZkEvm.Circuit
open Std.Tactic.BVDecide

def trieCodecChoose {width : Nat} (condition : BVExpr 1)
    (yes no : BVExpr width) : BVExpr width :=
  .bin no .xor (.bin (.bin yes .xor no) .and (.replicate width condition (by omega)))

def trieCodecEvmWord (first : Nat) : BVExpr 256 :=
  .append (scalarInput (first+3)) (.append (scalarInput (first+2))
    (.append (scalarInput (first+1)) (scalarInput first) rfl) rfl) rfl

def trieCodecByteSwap (bytes : Nat) (value : BVExpr (8*bytes)) : BVExpr (8*bytes) :=
  (List.range bytes).foldl (fun result byte => .bin result .xor
    (.un (.rotateLeft (8*byte)) (.extract 0 (8*bytes)
      (.extract (8*(bytes-1-byte)) 8 value)))) (.const 0)

/-- Decode inputs start with size, followed by encoded little-endian words. -/
def trieCodecEncodedByte (position : Nat) : BVExpr 8 :=
  .extract (8*(position%8)) 8 (scalarInput (1+position/8))

def trieCodecPayload (bytes : Nat) : BVExpr (8*bytes) :=
  (List.range bytes).foldl (fun result byte => .bin result .xor
    (.un (.rotateLeft (8*byte)) (.extract 0 (8*bytes)
      (trieCodecEncodedByte (byte+1))))) (.const 0)

/-- One bit per byte, in the byte's original position. Leading zero bytes
are found in this short bitmap rather than by counting individual bits. -/
def trieCodecNonzeroBytes (bytes : Nat) (value : BVExpr (8*bytes)) : BVExpr bytes :=
  (List.range bytes).foldl (fun result byte => .bin result .xor
    (.un (.rotateLeft byte) (.extract 0 bytes
      (anyBit (.extract (8*byte) 8 value))))) (.const 0)

/-- Both instantiations keep arithmetic and data shifts at their own width:
bytes8/count4/shift3 for nonce64; bytes32/count6/shift5 for EVM256. -/
def trieUIntEncodeCore (bytes countBits shiftBits : Nat) (value : BVExpr (8*bytes)) :
    Except String NamedCircuit := do
  let nonzeroBytes := trieCodecNonzeroBytes bytes value
  let leading : BVExpr countBits := .extract 0 countBits (.un .clz nonzeroBytes)
  let count := rippleSubtract (.const (.ofNat countBits bytes)) leading
  let large := BVExpr.bin (.extract 7 1 value) .or
    (anyBit (.extract 1 (bytes-1) nonzeroBytes))
  let single := BVExpr.bin (.un .not large) .and (anyBit (.extract 0 7 value))
  let shift := BVExpr.append (.extract 0 shiftBits leading) (.const (0 : BitVec 3)) rfl
  let body := BVExpr.shiftRight (trieCodecByteSwap bytes value) shift
  -- Only the first payload byte can be nonzero in the raw-single-byte case.
  let payload := BVExpr.bin body .xor (.extract 0 (8*bytes)
    (.bin (.extract 0 8 body) .and (.replicate 8 (.un .not large) rfl)))
  let tag := trieCodecChoose single (.extract 0 8 value)
    (.bin (.const 128) .add (.extract 0 8 count))
  let size := BVExpr.bin (.const (1 : BitVec 64)) .add
    (.extract 0 64 (.bin count .and (.replicate countBits large (by omega))))
  let encoded := BVExpr.append payload tag rfl
  let outputWords := bytes/8+1
  let ⟨_,expression⟩ := packWords (size ::
    (List.range outputWords).map (fun word => .extract (64*word) 64 encoded))
  return {
    name := s!"trie_uint{8*bytes}_encode"
    circuit := ← lower (Array.replicate (bytes/8) 64) expression }

def trieUIntDecodeCore (bytes countBits shiftBits : Nat) : Except String NamedCircuit := do
  let tag := trieCodecEncodedByte 0
  let single := BVExpr.un .not (.extract 7 1 tag)
  let count : BVExpr countBits := .extract 0 countBits tag
  let hasPayload := BVExpr.bin (.un .not single) .and (anyBit count)
  let leading := rippleSubtract (.const (.ofNat countBits bytes)) count
  let shift := BVExpr.append (.extract 0 shiftBits leading) (.const (0 : BitVec 3)) rfl
  let aligned := BVExpr.shiftRight (trieCodecByteSwap bytes (trieCodecPayload bytes)) shift
  let decoded := BVExpr.bin (.bin aligned .and (.replicate (8*bytes) hasPayload (by omega))) .xor
    (.extract 0 (8*bytes) (.bin tag .and (.replicate 8 single rfl)))
  let expectedSize := trieCodecChoose single (.const (1 : BitVec 64))
    (.bin (.const 1) .add (.extract 0 64 count))
  let first := trieCodecEncodedByte 1
  let one := BVExpr.un .not (anyBit (.bin count .xor (.const 1)))
  let guards := [
    .bin (scalarInput 0) .xor expectedSize,
    zeroExtend (unsignedLess (.const (.ofNat 8 (128+bytes))) tag) 63,
    zeroExtend (.bin single .and (.un .not (anyBit tag))) 63,
    zeroExtend (.bin hasPayload .and (.un .not (anyBit first))) 63,
    zeroExtend (.bin (.bin (.un .not single) .and one) .and (.un .not (.extract 7 1 first))) 63]
  let ordinary := (List.range (bytes/8)).map (fun word => .extract (64*word) 64 decoded)
  let ⟨_,expression⟩ := packWords (ordinary ++ guards)
  return {
    name := s!"trie_uint{8*bytes}_decode"
    circuit := ← lower (Array.replicate (bytes/8+2) 64) expression
    returns := some (bytes/8)
    zeroOutputs := (Array.range (64*guards.length)).map (· + 64*ordinary.length) }

def trieUIntEncode (wide : Bool) : Except String NamedCircuit :=
  if wide then trieUIntEncodeCore 32 6 5 (trieCodecEvmWord 0)
  else trieUIntEncodeCore 8 4 3 (scalarInput 0)

def trieUIntDecode (wide : Bool) : Except String NamedCircuit :=
  if wide then trieUIntDecodeCore 32 6 5 else trieUIntDecodeCore 8 4 3

/-- A prefix mask retaining the first count left-aligned nibbles.
The nine-bit shift includes256, so the empty and full masks are exact. -/
def trieCodecPathMask (count : BVExpr 7) : BVExpr 256 :=
  .un .not (.shiftRight (.const (~~~(0 : BitVec 256)))
    (.append count (.const (0 : BitVec 2)) rfl : BVExpr 9))

def trieCompactPathEncode : Except String NamedCircuit := do
  let path := trieCodecEvmWord 0
  let count : BVExpr 7 := .extract 0 7 (scalarInput 4)
  let leaf : BVExpr 1 := .extract 0 1 (scalarInput 5)
  let odd : BVExpr 1 := .extract 0 1 count
  let trimmed := BVExpr.bin path .and (trieCodecPathMask count)
  let payload := trieCodecChoose odd (.shiftLeft trimmed (.const (4 : BitVec 8))) trimmed
  let flag : BVExpr 2 := .append leaf odd rfl
  let tag := BVExpr.bin (.un (.rotateLeft 4) (.extract 0 8 flag)) .or
    (.extract 0 8 (.bin (.extract 252 4 path) .and (.replicate 4 odd rfl)))
  let encoded := BVExpr.append (trieCodecByteSwap 32 payload) tag rfl
  let size : BVExpr 6 := .bin (.extract 1 6 count) .add (.const 1)
  let ordinary := zeroExtend size 58 ::
    (List.range 5).map (fun word => .extract (64*word) 64 encoded)
  let guards := [zeroExtend (unsignedLess (.const 64) count) 63]
  let ⟨_,expression⟩ := packWords (ordinary ++ guards)
  return {
    name := "trie_compact_path_encode"
    circuit := ← lower (Array.replicate 6 64) expression
    returns := some 6
    zeroInputs := copyScalarBounds 4 7 ++ copyScalarBounds 5 1
    zeroOutputs := (Array.range (64*guards.length)).map (· + 64*ordinary.length) }

def trieCompactPathDecode : Except String NamedCircuit := do
  let size : BVExpr 6 := .extract 0 6 (scalarInput 0)
  let tag := trieCodecEncodedByte 0
  let odd : BVExpr 1 := .extract 4 1 tag
  let leaf : BVExpr 1 := .extract 5 1 tag
  let twice : BVExpr 7 := .append size (.const (0 : BitVec 1)) rfl
  let count : BVExpr 7 := .bin (rippleSubtract twice (.const 2)) .add (zeroExtend odd 6)
  let payload := trieCodecByteSwap 32 (trieCodecPayload 32)
  let oddPath := BVExpr.bin (.shiftRight payload (.const (4 : BitVec 8))) .or
    (.un (.rotateLeft 252) (.extract 0 256 (.extract 0 4 tag)))
  let path := BVExpr.bin (trieCodecChoose odd oddPath payload) .and (trieCodecPathMask count)
  let ordinary := wordLimbs path ++ [zeroExtend count 57,zeroExtend leaf 63]
  let guards := [
    zeroExtend (unsignedLess size (.const 1)) 63,
    zeroExtend (unsignedLess (.const 33) size) 63,
    zeroExtend (.extract 6 2 tag) 62,
    zeroExtend (.bin (.extract 0 4 tag) .and (.replicate 4 (.un .not odd) rfl)) 60,
    zeroExtend (unsignedLess (.const 64) count) 63]
  let ⟨_,expression⟩ := packWords (ordinary ++ guards)
  return {
    name := "trie_compact_path_decode"
    circuit := ← lower (Array.replicate 6 64) expression
    returns := some 6
    zeroInputs := copyScalarBounds 0 6
    zeroOutputs := (Array.range (64*guards.length)).map (· + 64*ordinary.length) }

def trieCodecWorkers : Except String (Array NamedCircuit) := do
  return #[← trieCompactPathEncode,← trieCompactPathDecode,
    ← trieUIntEncode true,← trieUIntDecode true,← trieUIntEncode false,← trieUIntDecode false]

end ZkEvm.Circuit
