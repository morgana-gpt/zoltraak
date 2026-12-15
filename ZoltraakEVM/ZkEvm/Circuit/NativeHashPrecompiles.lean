import ZkEvm.Circuit.IdentityPrecompile
import ZkEvm.Circuit.KeccakSlices

/-! Child SHA-256 and RIPEMD-160 drivers. A shared64-byte loader reads
suspended input histories and constructs real Merkle–Damgard padding.
Compression calls remain pure; the final32-byte result belongs to child RAM. -/
set_option autoImplicit false
namespace ZkEvm.Circuit
open Std.Tactic.BVDecide

def nativeHashInitialState (ripemd : Bool) : Array PortWord :=
  if ripemd then #[constantWord 0xefcdab8967452301,constantWord 0x1032547698badcfe,
    constantWord 0xc3d2e1f0,constantWord 0]
  else #[constantWord 0xbb67ae856a09e667,constantWord 0xa54ff53a3c6ef372,
    constantWord 0x9b05688c510e527f,constantWord 0x5be0cd191f83d9ab]

def nativeHashPrice (length : BVExpr 26) (ripemd : Bool) : BVExpr 64 :=
  let rounded : BVExpr 27 := .bin (zeroExtend length 1) .add (.const 31)
  let words : BVExpr 22 := .extract 5 22 rounded
  let wide : BVExpr 29 := zeroExtend words 7
  let wordCharge := if ripemd then rippleSubtract
      (.shiftLeft wide (.const (7 : BitVec 8))) (.shiftLeft wide (.const (3 : BitVec 8)))
    else .bin (.shiftLeft wide (.const (3 : BitVec 8))) .add
      (.shiftLeft wide (.const (2 : BitVec 8)))
  zeroExtend (.bin wordCharge .add (.const (if ripemd then 600 else 60))) 35

/-- Entry scalars: run,child,clock,gas,source owner,source byte address,
length,old descriptor timestamp. Only CALL-child admission uses26-bit ranges. -/
def nativeHashBegin (ripemd fails : Bool) : Except String NamedCircuit := do
  let length : BVExpr 26 := .extract 0 26 (scalarInput 6)
  let nonempty := anyBit length
  let address := if fails then scalarInput 5 else
    scalarChoice nonempty (zeroExtend (.extract 0 26 (scalarInput 5)) 38) (scalarInput 5)
  let endpoint : BVExpr 27 := .bin (zeroExtend (.extract 0 26 address) 1) .add (zeroExtend length 1)
  let price := nativeHashPrice length ripemd
  let ordinary := [add64 (scalarInput 2) (.const 1),scalarSubtract (scalarInput 3) price,
    zeroExtend length 38,address,gated nonempty address,
    .shiftLeft (zeroExtend length 38) (.const (3 : BitVec 8))]
  let guards := [carry (scalarInput 2),timestampGuard (scalarInput 7) (scalarInput 2),
    zeroExtend (if fails then .un .not (scalarLess (scalarInput 3) price)
      else scalarLess (scalarInput 3) price) 63] ++
    (if fails then [] else [gated nonempty (zeroExtend (.extract 26 1 endpoint) 63),
      gated nonempty (zeroExtend (.un .not (anyBit (.bin (scalarInput 4) .xor (scalarInput 1)))) 63)])
  let ⟨_,expression⟩ := packWords (ordinary ++ guards)
  let descriptor := #[inputWord 4,outputWord 3,outputWord 2,constantWord 0]
  return {
    name := s!"native_{if ripemd then "ripemd160" else "sha256"}_{if fails then "out_of_gas" else "begin"}"
    circuit := ← lower (Array.replicate 8 64) expression
    receives := #[#[constantWord 30,inputWord 0,inputWord 1,inputWord 2,
      constantWord (if ripemd then 3 else 2),constantWord 0,constantWord 0,inputWord 3,
      constantWord 0,constantWord 0,constantWord 0],
      memory 4 (inputWord 1) (constantWord 0x100) (inputWord 7) descriptor]
    sends := #[memory 4 (inputWord 1) (constantWord 0x100) (inputWord 2) descriptor] ++
      (if fails then #[#[constantWord 16,inputWord 0,inputWord 1,outputWord 0,constantWord 2,
        constantWord 0,constantWord 0,constantWord 0,constantWord 0]]
      else #[#[constantWord 66,inputWord 0,inputWord 1,outputWord 0,
        constantWord (if ripemd then 3 else 2),outputWord 1,constantWord 0,inputWord 4,
        outputWord 4,outputWord 2,outputWord 5,constantWord 0] ++ nativeHashInitialState ripemd])
    zeroInputs := copyScalarBounds 3 32
    zeroOutputs := (Array.range (64 * guards.length)).map (· + 64 * ordinary.length) }

/-- Cursor/pending payload: run,child,clock-or-block-ticket,algorithm,
gas,space,source owner,address,remaining,bit length,phase,four state carriers.
Phase0 needs input/tail,1 needs the second padding block,2 is ready to finish. -/
def nativeHashCursor (flag : Nat) (clock address remaining phase : PortWord)
    (state : Array PortWord := laneInputs 11 4) : Array PortWord :=
  #[constantWord flag,inputWord 0,inputWord 1,clock,inputWord 3,inputWord 4,inputWord 5,
    inputWord 6,address,remaining,inputWord 9,phase] ++ state

/-- Request67: run,child,ticket,clock,space,owner,address,count,
first padding bit,include length bit,little-endian length bit,bit length. -/
def nativeHashLoadJob (count first includeLength littleLength : PortWord) : Array PortWord :=
  #[constantWord 67,inputWord 0,inputWord 1,inputWord 2,inputWord 2,inputWord 5,
    inputWord 6,inputWord 7,count,first,includeLength,littleLength,inputWord 9]

inductive NativeHashStage where
  | full | tail | secondPadding
  deriving DecidableEq

def nativeHashDispatch (stage : NativeHashStage) : Except String NamedCircuit := do
  let full := stage == .full
  let second := stage == .secondPadding
  let short := scalarLess (scalarInput 8) (.const 56)
  let ordinary := [if full then add64 (scalarInput 7) (.const 64) else .const 0,
    if full then scalarSubtract (scalarInput 8) (.const 64) else .const 0,
    zeroExtend (.extract 0 1 (scalarInput 3)) 63,
    if full then .const 0 else if second then .const 2 else scalarChoice short (.const 2) (.const 1),
    if second then .const 1 else zeroExtend short 63]
  let endpoint : BVExpr 65 := .bin (zeroExtend (scalarInput 7) 1) .add (.const 64)
  let guards := if full then [borrow (scalarInput 8) (.const 64),zeroExtend (.extract 64 1 endpoint) 63]
    else if second then [] else [borrow (.const 63) (scalarInput 8)]
  let ⟨_,expression⟩ := packWords (ordinary ++ guards)
  return {
    name := s!"native_hash_request_{if full then "full" else if second then "second_padding" else "tail"}"
    circuit := ← lower (Array.replicate 15 64) expression
    receives := #[nativeHashCursor 66 (inputWord 2)
      (if second then constantWord 0 else inputWord 7)
      (if second then constantWord 0 else inputWord 8) (constantWord (if second then 1 else 0))]
    sends := #[nativeHashCursor 69 (inputWord 2) (outputWord 0) (outputWord 1) (outputWord 3),
      (nativeHashLoadJob (if full then constantWord 64 else if second then constantWord 0 else inputWord 8)
        (constantWord (if full || second then 0 else 1))
        (if full then constantWord 0 else outputWord 4) (outputWord 2)).set! 7
        (if second then constantWord 0 else inputWord 7)]
    zeroOutputs := (Array.range (64 * guards.length)).map (· + 64 * ordinary.length) }

def nativeHashLoaderRequest (count first includeLength littleLength : PortWord) : Array PortWord :=
  #[constantWord 67,inputWord 0,inputWord 1,inputWord 2,inputWord 3,inputWord 4,inputWord 5,
    inputWord 6,count,first,includeLength,littleLength,inputWord 11]

def nativeHashBlockReply : Array PortWord :=
  #[constantWord 68,inputWord 0,inputWord 1,inputWord 2,outputWord 0] ++ laneOutputs 1 8

def nativeHashSourceSpace : BVExpr 1 :=
  let space := scalarInput 4
  let equals := fun value => BVExpr.un .not (anyBit (.bin space .xor (.const (.ofNat 64 value))))
  .bin (.bin (equals 0) .or (equals 2)) .or (equals 5)

def nativeHashFixedByte (position : Nat) : BVExpr 8 :=
  let bit := 8 * (31-position%32)
  .extract (bit%64) 8 (scalarInput (12+4*(position/32)+bit/64))

def nativeHashFixedLane (position : Nat) : BVExpr 64 :=
  (List.range 8).foldl (fun result byte => .bin result .xor
    (.un (.rotateLeft (8*byte)) (zeroExtend (nativeHashFixedByte (position+byte)) 56))) (.const 0)

/-- Loader inputs0–11 request metadata;12–23 three EVM source words;
24–26 previous timestamps. All source addresses retain64-bit carriers. -/
def nativeHashLoadFull (alignment : Fin 32) : Except String NamedCircuit := do
  let count := if alignment.val = 0 then 2 else 3
  let base := BVExpr.shiftRight (scalarInput 6) (.const (5 : BitVec 8))
  let endpoint : BVExpr 65 := .bin (zeroExtend (scalarInput 6) 1) .add (.const 64)
  let ordinary := [add64 (scalarInput 3) (.const 1)] ++
    (List.range 8).map (fun lane => nativeHashFixedLane (alignment.val+8*lane)) ++
    (List.range 3).map (fun word => add64 base (.const (.ofNat 64 word)))
  let guards := [carry (scalarInput 3),zeroExtend (.extract 64 1 endpoint) 63,
    zeroExtend (.un .not nativeHashSourceSpace) 63,
    .bin (.bin (scalarInput 6) .and (.const 31)) .xor (.const (.ofNat 64 alignment.val))] ++
    (List.range count).map (fun word => timestampGuard (scalarInput (24+word)) (scalarInput 3))
  let ⟨_,expression⟩ := packWords (ordinary ++ guards)
  let mut receives := #[nativeHashLoaderRequest (constantWord 64) (constantWord 0) (constantWord 0) (inputWord 10)]
  let mut sends := #[nativeHashBlockReply]
  for word in [:count] do
    let record := fun time => copyMemory (inputWord 4) (inputWord 5) (outputWord (9+word)) time (laneInputs (12+4*word) 4)
    receives := receives.push (record (inputWord (24+word)))
    sends := sends.push (record (inputWord 3))
  return {
    name := s!"native_hash_load_full_{alignment.val}"
    circuit := ← lower (Array.replicate 27 64) expression
    receives
    sends
    zeroOutputs := (Array.range (64 * guards.length)).map (· + 64 * ordinary.length) }

/-- A first tail has count<64 and adds0x80. It includes the length exactly
when count<56. A second padding block is zero except for its final64 bits. -/
def nativeHashLoadTail (second : Bool) (emptyTail : Bool := false) : Except String NamedCircuit := do
  let noSource := second || emptyTail
  let count : BVExpr 6 := if noSource then .const 0 else .extract 0 6 (scalarInput 7)
  let first : BVExpr 1 := if second then .const 0 else .const 1
  let includes : BVExpr 1 := if noSource then .const 1 else unsignedLess count (.const 56)
  let little : BVExpr 1 := .extract 0 1 (scalarInput 10)
  let offset : BVExpr 5 := .extract 0 5 (scalarInput 6)
  let base := BVExpr.shiftRight (scalarInput 6) (.const (5 : BitVec 8))
  let span : BVExpr 8 := .bin (zeroExtend offset 3) .add (zeroExtend count 2)
  let nonempty := anyBit count
  let active := (List.range 3).map (fun word => .bin nonempty .and
    (unsignedLess (.const (.ofNat 8 (32*word))) span))
  let triple : BVExpr 768 := .append (keccakSliceInputWord 12)
    (.append (keccakSliceInputWord 16) (keccakSliceInputWord 20) rfl) rfl
  let aligned : BVExpr 512 := if noSource then .const 0 else
    .extract 256 512 (.shiftLeft triple (.append offset (.const (0 : BitVec 3)) rfl : BVExpr 8))
  let byteAt : Nat → BVExpr 8 := fun position =>
    let live := unsignedLess (.const (.ofNat 6 position)) count
    let data : BVExpr 8 := .bin (.extract (504-8*position) 8 aligned) .and (.replicate 8 live rfl)
    let atPad := BVExpr.bin first .and (.un .not (anyBit (.bin count .xor (.const (.ofNat 6 position)))))
    let pad : BVExpr 8 := .shiftLeft (zeroExtend atPad 7) (.const (7 : BitVec 8))
    let lengthByte : BVExpr 8 := if position < 56 then .const 0 else
      storageSelect little (.extract (8*(position-56)) 8 (scalarInput 11))
        (.extract (8*(63-position)) 8 (scalarInput 11))
    .bin (.bin data .xor pad) .xor (.bin lengthByte .and (.replicate 8 includes rfl))
  let lanes := (List.range 8).map (fun lane => (List.range 8).foldl
    (fun result byte => .bin result .xor
      (.un (.rotateLeft (8*byte)) (zeroExtend (byteAt (8*lane+byte)) 56))) (.const 0))
  let ordinary := [add64 (scalarInput 3) (.const 1)] ++ lanes ++
    (List.range 3).map (fun word => add64 base (.const (.ofNat 64 word))) ++
    active.map (fun enabled => zeroExtend enabled 63) ++
    [zeroExtend count 58,zeroExtend first 63,zeroExtend includes 63,zeroExtend little 63]
  let endpoint : BVExpr 65 := .bin (zeroExtend (scalarInput 6) 1) .add (zeroExtend count 59)
  let guards := [carry (scalarInput 3)] ++ (if noSource then [] else [
    gated nonempty (zeroExtend (.extract 64 1 endpoint) 63),zeroExtend (.un .not nativeHashSourceSpace) 63] ++
    (List.range 3).map (fun word => gated (active.getD word (.const 0))
      (timestampGuard (scalarInput (24+word)) (scalarInput 3))))
  let ⟨_,expression⟩ := packWords (ordinary ++ guards)
  let mut receives := #[nativeHashLoaderRequest (outputWord 15) (outputWord 16) (outputWord 17) (outputWord 18)]
  let mut sends := #[nativeHashBlockReply]
  if !noSource then
    for word in [:3] do
      let record := fun time => copyMemory (inputWord 4) (inputWord 5) (outputWord (9+word)) time (laneInputs (12+4*word) 4)
      receives := receives.push (record (inputWord (24+word)))
      sends := sends.push (record (.select (12+word) (inputWord 3) (inputWord (24+word))))
  return {
    name := if second then "native_hash_load_second_padding" else
      if emptyTail then "native_hash_load_empty_padding" else "native_hash_load_tail"
    circuit := ← lower (Array.replicate 27 64) expression
    receives
    sends
    zeroOutputs := (Array.range (64 * guards.length)).map (· + 64 * ordinary.length) }

/-- The loader's eight lanes have little-endian bytes. SHA numeric words
instead read each four-byte group big-endian; RIPEMD uses the lanes directly. -/
def nativeHashCompress (ripemd : Bool) : Except String NamedCircuit := do
  let message := (List.range 8).map (fun lane =>
    if ripemd then scalarInput (16+lane) else
      .un (.rotateLeft 32) (keccakSliceByteSwap (scalarInput (16+lane))))
  let ⟨_,expression⟩ := packWords (message ++ [timestampGuard (scalarInput 2) (scalarInput 15)])
  let prior := laneInputs 11 (if ripemd then 3 else 4) ++
    (if ripemd then #[constantWord 0] else #[])
  let next := laneInputs 24 (if ripemd then 3 else 4) ++
    (if ripemd then #[constantWord 0] else #[])
  let pending := (nativeHashCursor 69 (inputWord 2) (inputWord 7) (inputWord 8) (inputWord 10) prior)
    |>.set! 4 (constantWord (if ripemd then 3 else 2))
  let cursor := (nativeHashCursor 66 (inputWord 15) (inputWord 7) (inputWord 8) (inputWord 10) next)
    |>.set! 4 (constantWord (if ripemd then 3 else 2))
  return {
    name := s!"native_hash_{if ripemd then "ripemd160" else "sha256"}_compress"
    circuit := ← lower (Array.replicate 28 64) expression
    receives := #[pending,#[constantWord 68,inputWord 0,inputWord 1,inputWord 2,inputWord 15] ++ laneInputs 16 8]
    sends := #[cursor]
    calls := #[⟨if ripemd then "ripemd160_compress" else "sha256_compress",
      laneInputs 11 (if ripemd then 3 else 4) ++ laneOutputs 0 8,
      laneInputs 24 (if ripemd then 3 else 4)⟩]
    zeroOutputs := (Array.range 64).map (· + 8*64) }

def nativeHashSwap32 (value : BVExpr 32) : BVExpr 32 :=
  (List.range 4).foldl (fun result byte => .bin result .xor
    (.un (.rotateLeft (8*byte)) (zeroExtend (.extract (8*(3-byte)) 8 value) 24))) (.const 0)

def nativeHashFinish (ripemd : Bool) : Except String NamedCircuit := do
  let digest : List (BVExpr 64) := if ripemd then
    let word := fun index => nativeHashSwap32
      (.extract (32*(index%2)) 32 (scalarInput (11+index/2)))
    [.append (word 3) (word 4) rfl,.append (word 1) (word 2) rfl,zeroExtend (word 0) 32,.const 0]
  else (List.range 4).map (fun limb => .un (.rotateLeft 32) (scalarInput (14-limb)))
  let ordinary := digest ++ [add64 (scalarInput 2) (.const 1)]
  let guards := [carry (scalarInput 2),timestampGuard (.const 0) (scalarInput 2)]
  let ⟨_,expression⟩ := packWords (ordinary ++ guards)
  let state := laneInputs 11 (if ripemd then 3 else 4) ++ (if ripemd then #[constantWord 0] else #[])
  let cursor := (nativeHashCursor 66 (inputWord 2) (constantWord 0) (constantWord 0) (constantWord 2) state)
    |>.set! 4 (constantWord (if ripemd then 3 else 2))
  return {
    name := s!"native_{if ripemd then "ripemd160" else "sha256"}_finish"
    circuit := ← lower (Array.replicate 15 64) expression
    receives := #[cursor,memory 0 (inputWord 1) (constantWord 0) (constantWord 0) (Array.replicate 4 (constantWord 0))]
    sends := #[memory 0 (inputWord 1) (constantWord 0) (inputWord 2) (laneOutputs 0 4),
      #[constantWord 16,inputWord 0,inputWord 1,outputWord 4,constantWord 0,inputWord 4,
        inputWord 1,constantWord 0,constantWord 32]]
    zeroOutputs := (Array.range (64 * guards.length)).map (· + 64 * ordinary.length) }

def nativeHashPrecompileWorkers : Except String (Array NamedCircuit) := do
  let mut workers := #[]
  for ripemd in [false,true] do
    workers := workers ++ #[← nativeHashBegin ripemd false,← nativeHashBegin ripemd true]
  for stage in [NativeHashStage.full,.tail,.secondPadding] do
    workers := workers.push (← nativeHashDispatch stage)
  for alignment in List.finRange 32 do workers := workers.push (← nativeHashLoadFull alignment)
  workers := workers ++ #[← nativeHashLoadTail false,← nativeHashLoadTail true]
  for ripemd in [false,true] do
    workers := workers ++ #[← nativeHashCompress ripemd,← nativeHashFinish ripemd]
  workers := workers.push (← nativeHashLoadTail false true)
  return workers

end ZkEvm.Circuit
