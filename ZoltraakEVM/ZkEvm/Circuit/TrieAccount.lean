import ZkEvm.Circuit.TrieCodec

/-! Finite account-value RLP codecs. Nonce and balance retain their narrow
integer widths. Byte assembly shifts only the bounded scalar prefix and the
fixed 66-byte root suffix, rather than repeatedly shifting a full account. -/
set_option autoImplicit false
namespace ZkEvm.Circuit
open Std.Tactic.BVDecide

/-- Inline scalar expressions use the same nonzero-byte bitmap, byte wiring,
minimal integer cases and bounded alignment as the standalone trie codecs. -/
def trieAccountIntegerEncode (bytes countBits shiftBits : Nat)
    (value : BVExpr (8*bytes)) : BVExpr (8*bytes+8) × BVExpr 7 :=
  let nonzeroBytes := trieCodecNonzeroBytes bytes value
  let leading : BVExpr countBits := .extract 0 countBits (.un .clz nonzeroBytes)
  let count := rippleSubtract (.const (.ofNat countBits bytes)) leading
  let large := BVExpr.bin (.extract 7 1 value) .or
    (anyBit (.extract 1 (bytes-1) nonzeroBytes))
  let single := BVExpr.bin (.un .not large) .and (anyBit (.extract 0 7 value))
  let shift := BVExpr.append (.extract 0 shiftBits leading) (.const (0 : BitVec 3)) rfl
  let body := BVExpr.shiftRight (trieCodecByteSwap bytes value) shift
  let payload := BVExpr.bin body .xor (.extract 0 (8*bytes)
    (.bin (.extract 0 8 body) .and (.replicate 8 (.un .not large) rfl)))
  let tag := trieCodecChoose single (.extract 0 8 value)
    (.bin (.const 128) .add (.extract 0 8 count))
  let size : BVExpr 7 := .bin (.const 1) .add
    (.extract 0 7 (.bin count .and (.replicate countBits large (by omega))))
  (.append payload tag rfl,size)

/-- Return the integer, its prefix-derived encoded size, and canonicality
guards. The account's exact outer extent binds both scalar extents together. -/
def trieAccountIntegerDecode (bytes countBits shiftBits : Nat)
    (encoded : BVExpr (8*bytes+8)) :
    BVExpr (8*bytes) × BVExpr 7 × List (BVExpr 64) :=
  let tag := BVExpr.extract 0 8 encoded
  let first := BVExpr.extract 8 8 encoded
  let single := BVExpr.un .not (.extract 7 1 tag)
  let count : BVExpr countBits := .extract 0 countBits tag
  let hasPayload := BVExpr.bin (.un .not single) .and (anyBit count)
  let leading := rippleSubtract (.const (.ofNat countBits bytes)) count
  let shift := BVExpr.append (.extract 0 shiftBits leading) (.const (0 : BitVec 3)) rfl
  let aligned := BVExpr.shiftRight
    (trieCodecByteSwap bytes (.extract 8 (8*bytes) encoded)) shift
  let decoded := BVExpr.bin (.bin aligned .and (.replicate (8*bytes) hasPayload (by omega))) .xor
    (.extract 0 (8*bytes) (.bin tag .and (.replicate 8 single rfl)))
  let size := trieCodecChoose single (.const (1 : BitVec 7))
    (.bin (.const 1) .add (.extract 0 7 count))
  let one := BVExpr.un .not (anyBit (.bin count .xor (.const 1)))
  let guards := [
    zeroExtend (unsignedLess (.const (.ofNat 8 (128+bytes))) tag) 63,
    zeroExtend (.bin single .and (.un .not (anyBit tag))) 63,
    zeroExtend (.bin hasPayload .and (.un .not (anyBit first))) 63,
    zeroExtend (.bin (.bin (.un .not single) .and one) .and (.un .not (.extract 7 1 first))) 63]
  (decoded,size,guards)

/-- Fixed byte window from decode input carriers, excluding input zero (size).
The byte after the declared extent may be arbitrary; scalar and root windows
discard it before any returned value or validity check uses it. -/
def trieAccountWindow (start bytes : Nat) : BVExpr (8*bytes) :=
  (List.range bytes).foldl (fun result byte => .bin result .xor
    (.un (.rotateLeft (8*byte)) (.extract 0 (8*bytes)
      (trieCodecEncodedByte (start+byte))))) (.const 0)

/-- Six conditional fixed rotations. Encoding uses a 40-byte window and
derives a rotation in 0…39; no general-purpose integer modulo is involved. -/
def trieAccountRotateBytes (value : BVExpr 320) (rotation : BVExpr 6) : BVExpr 320 :=
  (List.range 6).foldl (fun result bit => trieCodecChoose (.extract bit 1 rotation)
    (.un (.rotateRight (8*2^bit)) result) result) value

def trieAccountWindowStage {width : Nat} (bytes bit : Nat)
    (value : BVExpr width) (offset : BVExpr 6) : BVExpr (8*bytes) :=
  trieCodecChoose (.extract bit 1 offset)
    (.extract (8*2^bit) (8*bytes) value) (.extract 0 (8*bytes) value)

/-- Select only the requested byte window, resolving high offset bits first
and trimming after each choice. This avoids shifting the entire source at
every stage just to extract a short result afterwards. -/
def trieAccountReadWindow {width : Nat} (bytes : Nat)
    (value : BVExpr width) (offset : BVExpr 6) : BVExpr (8*bytes) :=
  let level5 := trieAccountWindowStage (bytes+31) 5 value offset
  let level4 := trieAccountWindowStage (bytes+15) 4 level5 offset
  let level3 := trieAccountWindowStage (bytes+7) 3 level4 offset
  let level2 := trieAccountWindowStage (bytes+3) 2 level3 offset
  let level1 := trieAccountWindowStage (bytes+1) 1 level2 offset
  trieAccountWindowStage bytes 0 level1 offset

def trieAccountEncode : Except String NamedCircuit := do
  let (encodedNonce,nonceEncodedSize) := trieAccountIntegerEncode 8 4 3 (scalarInput 0)
  let (encodedBalance,balanceEncodedSize) := trieAccountIntegerEncode 32 6 5 (trieCodecEvmWord 1)
  let scalarEncodedSize : BVExpr 7 := .bin nonceEncodedSize .add balanceEncodedSize
  let listPayloadSize : BVExpr 7 := .bin scalarEncodedSize .add (.const 66)
  let encodedSize : BVExpr 7 := .bin listPayloadSize .add (.const 2)
  let balanceTag := BVExpr.extract 0 8 encodedBalance
  let balanceHasPayload := BVExpr.bin (.extract 7 1 balanceTag) .and
    (anyBit (.extract 0 6 balanceTag))
  let balanceValue := trieCodecEvmWord 1
  let balancePayloadValue := BVExpr.bin balanceValue .xor (.extract 0 256
    (.bin (.extract 0 7 balanceValue) .and (.replicate 7 (.un .not balanceHasPayload) rfl)))
  let balanceLeadingBytes : BVExpr 6 := .extract 0 6 (.un .clz (trieCodecNonzeroBytes 32 balanceValue))
  -- Relative to byte two of the scalar prefix, payload position is
  -- nonceEncodedSize−1−balanceLeadingBytes, between −32 and 8 bytes. The
  -- forty-byte window has eight literal zero bytes above the balance value,
  -- so this rotation neither loses nor wraps a nonzero byte.
  let balanceSignedRotation : BVExpr 7 := rippleSubtract
    (.bin (zeroExtend balanceLeadingBytes 1) .add (.const 1)) nonceEncodedSize
  let balanceRotation : BVExpr 6 := .extract 0 6
    (trieCodecChoose (.extract 6 1 balanceSignedRotation)
      (.bin balanceSignedRotation .add (.const 40)) balanceSignedRotation)
  let alignedBalancePayload := trieAccountRotateBytes
    (.extract 0 320 (trieCodecByteSwap 32 balancePayloadValue)) balanceRotation
  let balanceTagShift := BVExpr.append (.extract 0 4 nonceEncodedSize) (.const (0 : BitVec 3)) rfl
  let movedBalanceTag : BVExpr 80 := .shiftLeft (.extract 0 80 balanceTag) balanceTagShift
  let scalarPrefix : BVExpr 336 := .bin (.extract 0 336 encodedNonce) .xor
    (.bin (.extract 0 336 movedBalanceTag) .xor
      (.shiftLeft (.extract 0 336 alignedBalancePayload) (.const (16 : BitVec 8))))
  let storageRootBytes := trieCodecByteSwap 32 (trieCodecEvmWord 5)
  let codeHashBytes := trieCodecByteSwap 32 (trieCodecEvmWord 9)
  let rootSuffix : BVExpr 528 := .append codeHashBytes
    (.append (.const (160 : BitVec 8)) (.append storageRootBytes (.const (160 : BitVec 8)) rfl) rfl) rfl
  let rootOffsetDelta : BVExpr 6 := .extract 0 6 (rippleSubtract scalarEncodedSize (.const 2))
  let rootByteShift : BVExpr 9 := .append rootOffsetDelta (.const (0 : BitVec 3)) rfl
  let movedRootSuffix : BVExpr 848 := .shiftLeft (.extract 0 848 rootSuffix) rootByteShift
  let listHeader : BVExpr 16 := .append (.extract 0 8 listPayloadSize) (.const (248 : BitVec 8)) rfl
  let encoded : BVExpr 880 := .bin (.extract 0 880 listHeader) .xor
    (.bin (.shiftLeft (.extract 0 880 scalarPrefix) (.const (16 : BitVec 8))) .xor
      (.shiftLeft (.extract 0 880 movedRootSuffix) (.const (32 : BitVec 8))))
  let ordinary := zeroExtend encodedSize 57 ::
    (List.range 14).map (fun word => .extract (64*word) 64 encoded)
  let ⟨_,expression⟩ := packWords ordinary
  return {
    name := "trie_account_encode"
    circuit := ← lower (Array.replicate 13 64) expression }

def trieAccountDecode : Except String NamedCircuit := do
  let (nonceValue,nonceEncodedSize,nonceCanonicalityGuards) := trieAccountIntegerDecode 8 4 3 (trieAccountWindow 2 9)
  -- Only the tag and first payload byte are needed before the root offset
  -- is known. Do not align all 33 balance bytes just to read these two.
  let balanceHeaderBytes := trieAccountReadWindow 2 (trieAccountWindow 2 11)
    (zeroExtend (.extract 0 4 nonceEncodedSize) 2)
  let (_,balanceEncodedSize,balanceCanonicalityGuards) := trieAccountIntegerDecode 32 6 5
    (.extract 0 264 balanceHeaderBytes)
  let scalarEncodedSize : BVExpr 7 := .bin nonceEncodedSize .add balanceEncodedSize
  let listPayloadSize : BVExpr 7 := .bin scalarEncodedSize .add (.const 66)
  let encodedSize : BVExpr 7 := .bin listPayloadSize .add (.const 2)
  -- The exact-size guard below authenticates this supplied end position.
  -- Using it directly keeps the wide selectors independent of the already
  -- selected balance header, without accepting an independent offset claim.
  let rootOffsetDelta : BVExpr 6 := .extract 0 6
    (rippleSubtract (.extract 0 7 (scalarInput 0)) (.const 70))
  let rootSuffix := trieAccountReadWindow 66 (trieAccountWindow 4 106) rootOffsetDelta
  -- The balance ends immediately before the root suffix. Left zero padding
  -- handles short accounts, where that 32-byte window begins before byte zero.
  let paddedPrecedingBytes : BVExpr 576 := .append (trieAccountWindow 0 44)
    (.const (0 : BitVec 224)) rfl
  let balanceTailValue := trieCodecByteSwap 32 (trieAccountReadWindow 32 paddedPrecedingBytes rootOffsetDelta)
  let balanceTag := BVExpr.extract 0 8 balanceHeaderBytes
  let balanceIsTagged := BVExpr.extract 7 1 balanceTag
  let balancePayloadCount : BVExpr 6 := .bin (.extract 0 6 balanceTag) .and
    (.replicate 6 balanceIsTagged rfl)
  let balanceMaskShift : BVExpr 9 := .append balancePayloadCount (.const (0 : BitVec 3)) rfl
  let balancePayloadMask : BVExpr 256 := .un .not
    (.shiftLeft (.const (~~~(0 : BitVec 256))) balanceMaskShift)
  let balanceValue := BVExpr.bin (.bin balanceTailValue .and balancePayloadMask) .xor
    (.extract 0 256 (.bin balanceTag .and (.replicate 8 (.un .not balanceIsTagged) rfl)))
  let storageRootValue := trieCodecByteSwap 32 (.extract 8 256 rootSuffix)
  let codeHashValue := trieCodecByteSwap 32 (.extract 272 256 rootSuffix)
  let ordinary := nonceValue :: (wordLimbs balanceValue ++ wordLimbs storageRootValue ++ wordLimbs codeHashValue)
  let guards := nonceCanonicalityGuards ++ balanceCanonicalityGuards ++ [
    zeroExtend (.bin (trieCodecEncodedByte 0) .xor (.const 248)) 56,
    zeroExtend (.bin (trieCodecEncodedByte 1) .xor (.extract 0 8 listPayloadSize)) 56,
    .bin (scalarInput 0) .xor (zeroExtend encodedSize 57),
    zeroExtend (.bin (.extract 0 8 rootSuffix) .xor (.const 160)) 56,
    zeroExtend (.bin (.extract 264 8 rootSuffix) .xor (.const 160)) 56]
  let ⟨_,expression⟩ := packWords (ordinary ++ guards)
  return {
    name := "trie_account_decode"
    circuit := ← lower (Array.replicate 15 64) expression
    returns := some 13
    zeroOutputs := (Array.range (64*guards.length)).map (· + 64*ordinary.length) }

def trieAccountWorkers : Except String (Array NamedCircuit) := do
  return #[← trieAccountEncode,← trieAccountDecode]

end ZkEvm.Circuit
