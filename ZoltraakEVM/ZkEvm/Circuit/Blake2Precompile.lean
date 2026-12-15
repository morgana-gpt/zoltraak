import ZkEvm.Circuit.IdentityPrecompile
import ZkEvm.Circuit.KeccakSlices

/-! EIP-152 native driver. Fixed-alignment loaders authenticate its 213 bytes
and initialize the work vector. Ten Rust DSL workers implement the counted
round loop on flag 70. Finalization writes a stable 64-byte child RAM result. -/
set_option autoImplicit false
namespace ZkEvm.Circuit
open Std.Tactic.BVDecide

def blake2IV : Array Nat := #[
  0x6a09e667f3bcc908,0xbb67ae8584caa73b,0x3c6ef372fe94f82b,0xa54ff53a5f1d36f1,
  0x510e527fade682d1,0x9b05688c2b3e6c1f,0x1f83d9abfb41bd6b,0x5be0cd19137e2179]

/-- Source bytes begin at physical word 8, as eight EVM words. -/
def blake2SourceByte (position : Nat) : BVExpr 8 :=
  let bit := 8 * (31 - position % 32)
  .extract (bit % 64) 8 (scalarInput (8 + 4 * (position / 32) + bit / 64))

def blake2SourceLane (position : Nat) : BVExpr 64 :=
  (List.range 8).foldl (fun result byte => .bin result .xor
    (.un (.rotateLeft (8 * byte)) (zeroExtend (blake2SourceByte (position+byte)) 56))) (.const 0)

def blake2Rounds (alignment : Nat) : BVExpr 64 :=
  (List.range 4).foldl (fun result byte => .bin result .xor
    (.un (.rotateLeft (8 * (3-byte))) (zeroExtend (blake2SourceByte (alignment+byte)) 56))) (.const 0)

def blake2SourceNamespace (input : Nat) : BVExpr 64 :=
  .shiftLeft (zeroExtend (.extract 1 1 (scalarInput input)) 63) (.const (1 : BitVec 8))

def blake2InputEndpoint (offset : BVExpr 64) : BVExpr 64 :=
  zeroExtend (.extract 64 1 (BVExpr.bin (zeroExtend offset 1) .add (.const 213))) 63

def blake2NativeControl : Array PortWord :=
  #[constantWord 30,inputWord 0,inputWord 1,inputWord 2,constantWord 9,
    constantWord 0,constantWord 0,inputWord 3,constantWord 0,constantWord 0,constantWord 0]

def blake2FailureHalt (clock : PortWord) : Array PortWord :=
  #[constantWord 16,inputWord 0,inputWord 1,clock,constantWord 2,
    constantWord 0,constantWord 0,constantWord 0,constantWord 0]

/-- Inputs 0–7: run, child, clock, gas, source owner, source offset,
source length, descriptor timestamp. Inputs 8–39 hold eight source words,
40–47 their old timestamps; 48 is the source namespace (0 or 2).
A literal 213-byte descriptor binds admission. -/
def blake2PrecompileEnter (alignment : Fin 32) : Except String NamedCircuit := do
  let sourceWordCount := (alignment.val + 213 + 31) / 32
  let offset := scalarInput 5
  let base := BVExpr.shiftRight offset (.const (5 : BitVec 8))
  let rounds := blake2Rounds alignment.val
  let gas := zeroExtend (.extract 0 32 (scalarInput 3)) 32
  let finalByte := blake2SourceByte (alignment.val+212)
  let h := (List.range 8).map (fun lane => blake2SourceLane (alignment.val+4+8*lane))
  let message := (List.range 16).map (fun lane => blake2SourceLane (alignment.val+68+8*lane))
  let work := h ++ (List.range 8).map (fun lane =>
    let initial := scalarConstant blake2IV[lane]!
    if lane == 4 then .bin initial .xor (blake2SourceLane (alignment.val+196))
    else if lane == 5 then .bin initial .xor (blake2SourceLane (alignment.val+204))
    else if lane == 6 then .bin initial .xor (.replicate 64 (.extract 0 1 finalByte) rfl)
    else initial)
  let ordinary := [add64 (scalarInput 2) (.const 1),scalarSubtract gas rounds,offset,rounds] ++
    h ++ message ++ work ++ [blake2SourceNamespace 48] ++
    (List.range sourceWordCount).map (fun index => add64 base (scalarConstant index))
  let guards := [carry (scalarInput 2),blake2InputEndpoint offset,borrow gas rounds,
    zeroExtend (.extract 1 7 finalByte) 57,
    .bin (.bin offset .and (.const 31)) .xor (.const (.ofNat 64 alignment.val)),
    timestampGuard (scalarInput 7) (scalarInput 2)] ++
    (List.range sourceWordCount).map (fun index => timestampGuard (scalarInput (40+index)) (scalarInput 2))
  let ⟨_,expression⟩ := packWords (ordinary ++ guards)
  let descriptor := #[inputWord 4,outputWord 2,constantWord 213,outputWord 44]
  let mut receives := #[blake2NativeControl,
    memory 4 (inputWord 1) (constantWord 0x100) (inputWord 7) descriptor]
  let mut sends := #[memory 4 (inputWord 1) (constantWord 0x100) (inputWord 2) descriptor,
    #[constantWord 70,inputWord 0,inputWord 1,outputWord 0,outputWord 1,outputWord 3,constantWord 0] ++
      laneOutputs 4 40]
  for index in [:sourceWordCount] do
    let record := fun time => copyMemory (outputWord 44) (inputWord 4) (outputWord (45+index)) time
      (laneInputs (8+4*index) 4)
    receives := receives.push (record (inputWord (40+index)))
    sends := sends.push (record (inputWord 2))
  return {
    name := s!"native_blake2f_enter_{alignment.val}"
    circuit := ← lower (Array.replicate 49 64) expression
    zeroInputs := copyScalarBounds 3 32
    zeroOutputs := (Array.range (64 * guards.length)).map (· + 64 * ordinary.length)
    receives
    sends }

def blake2PrecompileBadLength : Except String NamedCircuit := do
  let guards := [carry (scalarInput 2),timestampGuard (scalarInput 7) (scalarInput 2),
    zeroExtend (.un .not (anyBit (.bin (scalarInput 6) .xor (.const 213)))) 63]
  let ⟨_,expression⟩ := packWords ([add64 (scalarInput 2) (.const 1),blake2SourceNamespace 8] ++ guards)
  let descriptor := #[inputWord 4,inputWord 5,inputWord 6,outputWord 1]
  return {
    name := "native_blake2f_bad_length"
    circuit := ← lower (Array.replicate 9 64) expression
    zeroInputs := copyScalarBounds 3 32
    zeroOutputs := (Array.range (64 * guards.length)).map (· + 128)
    receives := #[blake2NativeControl,
      memory 4 (inputWord 1) (constantWord 0x100) (inputWord 7) descriptor]
    sends := #[memory 4 (inputWord 1) (constantWord 0x100) (inputWord 2) descriptor,
      blake2FailureHalt (outputWord 0)] }

/-- Valid length but invalid final byte or insufficient gas. Inputs 8–19
are the first two source words and the final-byte word; 20–22 timestamps;
23 is the source namespace (0 or 2). -/
def blake2PrecompilePessimistic : Except String NamedCircuit := do
  let offset := scalarInput 5
  let alignment : BVExpr 5 := .extract 0 5 offset
  let base := BVExpr.shiftRight offset (.const (5 : BitVec 8))
  let rounds := zeroExtend (.extract 224 32
    (copyWordWindow (keccakSliceInputWord 8) (keccakSliceInputWord 12) alignment)) 32
  let lastAddress := add64 offset (.const 212)
  let finalByte := instructionByte (keccakSliceInputWord 16) lastAddress
  let secondActive := scalarLess (.const 28) (zeroExtend alignment 59)
  let failure := BVExpr.bin (scalarLess (zeroExtend (.extract 0 32 (scalarInput 3)) 32) rounds)
    .or (anyBit (.shiftRight finalByte (.const (1 : BitVec 8))))
  let ordinary := [add64 (scalarInput 2) (.const 1),offset,base,add64 base (.const 1),
    .shiftRight lastAddress (.const (5 : BitVec 8)),zeroExtend secondActive 63,blake2SourceNamespace 23]
  let guards := [carry (scalarInput 2),blake2InputEndpoint offset,
    timestampGuard (scalarInput 7) (scalarInput 2),
    zeroExtend (.un .not failure) 63,timestampGuard (scalarInput 20) (scalarInput 2),
    gated secondActive (timestampGuard (scalarInput 21) (scalarInput 2)),
    timestampGuard (scalarInput 22) (scalarInput 2)]
  let ⟨_,expression⟩ := packWords (ordinary ++ guards)
  let descriptor := #[inputWord 4,outputWord 1,constantWord 213,outputWord 6]
  let record := fun word index time => copyMemory (outputWord 6) (inputWord 4) (outputWord index) time
    (laneInputs word 4)
  return {
    name := "native_blake2f_pessimistic"
    circuit := ← lower (Array.replicate 24 64) expression
    zeroInputs := copyScalarBounds 3 32
    zeroOutputs := (Array.range (64 * guards.length)).map (· + 64 * ordinary.length)
    receives := #[blake2NativeControl,
      memory 4 (inputWord 1) (constantWord 0x100) (inputWord 7) descriptor,
      record 8 2 (inputWord 20),record 12 3 (inputWord 21),record 16 4 (inputWord 22)]
    sends := #[memory 4 (inputWord 1) (constantWord 0x100) (inputWord 2) descriptor,
      record 8 2 (inputWord 2),record 12 3 (.select 5 (inputWord 2) (inputWord 21)),
      record 16 4 (inputWord 2),blake2FailureHalt (outputWord 0)] }

/-- Cursor payload 0–45; old output-RAM timestamps 46–47. Source output
bytes are low-first in each BLAKE lane, then stored in EVM byte order. -/
def blake2PrecompileFinish : Except String NamedCircuit := do
  let digest := (List.range 8).map (fun lane => keccakSliceByteSwap
    (.bin (.bin (scalarInput (6+lane)) .xor (scalarInput (30+lane)))
      .xor (scalarInput (38+lane))))
  let guards := [carry (scalarInput 2),timestampGuard (scalarInput 46) (scalarInput 2),
    timestampGuard (scalarInput 47) (scalarInput 2)]
  let ⟨_,expression⟩ := packWords ([add64 (scalarInput 2) (.const 1)] ++ digest ++ guards)
  let word0 := #[outputWord 4,outputWord 3,outputWord 2,outputWord 1]
  let word1 := #[outputWord 8,outputWord 7,outputWord 6,outputWord 5]
  return {
    name := "native_blake2f_finish"
    circuit := ← lower (Array.replicate 48 64) expression
    zeroOutputs := (Array.range (64 * guards.length)).map (· + 9 * 64)
    receives := #[#[constantWord 70] ++ laneInputs 0 4 ++ #[constantWord 0,inputWord 5] ++ laneInputs 6 40,
      memory 0 (inputWord 1) (constantWord 0) (inputWord 46) (Array.replicate 4 (constantWord 0)),
      memory 0 (inputWord 1) (constantWord 1) (inputWord 47) (Array.replicate 4 (constantWord 0))]
    sends := #[memory 0 (inputWord 1) (constantWord 0) (inputWord 2) word0,
      memory 0 (inputWord 1) (constantWord 1) (inputWord 2) word1,
      #[constantWord 16,inputWord 0,inputWord 1,outputWord 0,constantWord 0,inputWord 3,
        inputWord 1,constantWord 0,constantWord 64]] }

def blake2PrecompileWorkers : Except String (Array NamedCircuit) := do
  let mut workers := #[← blake2PrecompileBadLength,← blake2PrecompilePessimistic,
    ← blake2PrecompileFinish]
  for alignment in List.finRange 32 do
    workers := workers.push (← blake2PrecompileEnter alignment)
  return workers

end ZkEvm.Circuit
