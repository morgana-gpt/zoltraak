import ZkEvm.Circuit.RootFrame
import ZkEvm.Circuit.CreationAddress
import ZkEvm.Circuit.CodeLoading

/-! Root CREATE starts at the actual pre-create state. It increments the
sender nonce before the constructor journal, derives its address from the
old nonce through41/42, and keeps that increment on collision or rollback.
CALL admission instead retains its already-incremented transaction cut.
There is no CALL gas split or synthetic parent frame. -/
set_option autoImplicit false
namespace ZkEvm.Circuit
open Std.Tactic.BVDecide

/- Head-receiving components append one full64 previous-frontier scalar after
   the documented input prefix; see Concrete-journal-frontier.md for exact slots.
   The guard binds it to the existing authenticated operation clock. -/

def rootCreateRecord (stage : RootEntryStage) (clock : PortWord) : Array PortWord :=
  (rootEntryRecord stage clock).set! 6 (constantWord 1)

def rootCreateSender : Except String NamedCircuit := do
  let clock := scalarInput 4
  let nonce := scalarInput 27
  let amount := callResolutionInputWord 12
  let activeBalance := anyBit amount
  let ordinary := [add64 clock (.const 1),add64 nonce (.const 1),zeroExtend activeBalance 63]
  let guards := [carry clock,timestampGuard (scalarInput 31) clock,
    carry nonce,
    gated activeBalance (timestampGuard (scalarInput 36) clock),
    zeroExtend (.bin activeBalance .and (unsignedLess (callResolutionInputWord 32) amount)) 63]
  let ⟨_,expression⟩ := packWords (ordinary ++ guards)
  let account := fun key stamp value => kvPort (constantWord 16) (laneInputs 6 3) (inputWord 2)
    #[constantWord key,constantWord 0,constantWord 0,constantWord 0] stamp value
  let incoming := (List.range 3).foldl (fun p i => p.set! (10+i) (constantWord 0))
    (rootCreateRecord .createSender (inputWord 4))
  let outgoing := (List.range 3).foldl (fun p i => p.set! (10+i) (constantWord 0))
    (rootCreateRecord .createAddress (outputWord 0))
  return {
    name := "root_create_sender"
    circuit := ← lower (Array.replicate 37 64) expression
    receives := #[incoming,account 2 (inputWord 31) (laneInputs 27 4),
      account 0 (inputWord 36) (laneInputs 32 4)]
    sends := #[outgoing,account 2 (inputWord 4)
      #[outputWord 1,inputWord 28,inputWord 29,inputWord 30],
      account 0 (.select 2 (inputWord 4) (inputWord 36)) (laneInputs 32 4),
      #[constantWord 41,inputWord 1,outputWord 0,constantWord 0] ++ laneInputs 6 3 ++
        #[inputWord 27] ++ Array.replicate 7 (constantWord 0)]
    zeroOutputs := (Array.range (64*guards.length)).map (· + 64*ordinary.length) }

def rootCreateAddressJoin : Except String NamedCircuit := do
  let canonicalTop := zeroExtend (.extract 0 32 (scalarInput 29)) 32
  let incoming := (List.range 3).foldl (fun p i => p.set! (10+i) (constantWord 0))
    (rootCreateRecord .createAddress (inputWord 4))
  let outgoing := (rootCreateRecord .createTarget (inputWord 4)).set! 10 (inputWord 27)
    |>.set! 11 (inputWord 28) |>.set! 12 (outputWord 0)
  return {
    name := "root_create_address_join"
    circuit := ← lower (Array.replicate 30 64) canonicalTop
    receives := #[incoming,#[constantWord 42,inputWord 1,inputWord 4,inputWord 27,inputWord 28,outputWord 0]]
    sends := #[outgoing] }

/-- Extras27..30 are target metadata,31..34 raw code hash,35..37 their
last stamps and prelude warmth stamp. Nonce or nonempty/nonzero raw hash
collides. Warmth is already1; no root message access fee or warm undo. -/
def rootCreateTarget (collision : Bool) : Except String NamedCircuit := do
  let clock := scalarInput 4
  let hash := callResolutionInputWord 31
  let hashEmpty := BVExpr.un .not (anyBit (.bin hash .xor (.const (.ofNat 256
    0xc5d2460186f7233c927e7db2dcc703c0e500b653ca82273b7bfad8045d85a470))))
  let collides := BVExpr.bin (anyBit (scalarInput 27)) .or
    (.bin (anyBit hash) .and (.un .not hashEmpty))
  let ordinary := [add64 clock (.const 1)]
  let guards := [carry clock,timestampGuard (scalarInput 35) clock,timestampGuard (scalarInput 36) clock,
    timestampGuard (scalarInput 37) clock,
    zeroExtend (if collision then .un .not collides else collides) 63]
  let ⟨_,expression⟩ := packWords (ordinary ++ guards)
  let key := fun index => #[constantWord index,constantWord 0,constantWord 0,constantWord 0]
  let account := fun index stamp value => kvPort (constantWord 16) (laneInputs 9 3) (inputWord 2) (key index) stamp value
  let warm := fun stamp => kvPort (constantWord 14) (laneInputs 9 3) (inputWord 2) (key 0) stamp (key 1)
  return {
    name := if collision then "root_create_collision" else "root_create_target"
    circuit := ← lower (Array.replicate 38 64) expression
    receives := #[rootCreateRecord .createTarget (inputWord 4),
      account 2 (inputWord 35) (laneInputs 27 4),account 1 (inputWord 36) (laneInputs 31 4),warm (inputWord 37)]
    sends := #[if collision then #[constantWord 71,inputWord 1,inputWord 3,outputWord 0,
      constantWord 2,constantWord 0,constantWord 0,constantWord 0,constantWord 0,constantWord 0]
      else rootCreateRecord .createBirth (outputWord 0),
      account 2 (inputWord 4) (laneInputs 27 4),account 1 (inputWord 4) (laneInputs 31 4),warm (inputWord 4)]
    zeroOutputs := (Array.range (64*guards.length)).map (· + 64*ordinary.length) }

/-- Birth preserves existing code fields/storage, sets N1/E1 and created1.
Metadata/C are journal indices0/1, followed by balances2/3 for positive
value. Actual current nonce0 is reconstructed in every old metadata port. -/
def rootCreateBirth (transfers : Bool) : Except String NamedCircuit := do
  let clock := scalarInput 4
  let amount := callResolutionInputWord 12
  let ordinary := [add64 clock (.const 1),.const 1] ++
    wordLimbs (undoHeader (rootEntryAddress 9) (scalarInput 2) 16) ++
    wordLimbs (undoHeader (rootEntryAddress 9) (scalarInput 2) 22) ++
    (if transfers then wordLimbs (undoHeader (rootEntryAddress 6) (scalarInput 2) 16) ++
      wordLimbs (rippleSubtract (callResolutionInputWord 32) amount) ++
      wordLimbs (rippleAdd (callResolutionInputWord 36) amount).1 else [])
  let previousJournalFrontier : BVExpr 64 := scalarInput (if transfers then 42 else 32)
  let guards := [journalFrontierGuard previousJournalFrontier clock,carry clock,timestampGuard (scalarInput 31) clock] ++
    (if transfers then [timestampGuard (scalarInput 40) clock,timestampGuard (scalarInput 41) clock,
      zeroExtend (.un .not (anyBit amount)) 63,
      zeroExtend (unsignedLess (callResolutionInputWord 32) amount) 63,
      zeroExtend (.un .not (anyBit (.bin (rootEntryAddress 6) .xor (rootEntryAddress 9)))) 63] else [])
  let ⟨_,expression⟩ := packWords (ordinary ++ guards)
  let key := fun index => #[constantWord index,constantWord 0,constantWord 0,constantWord 0]
  let zero := Array.replicate 4 (constantWord 0)
  let account := fun owner index stamp value => kvPort (constantWord 16) owner (inputWord 2) (key index) stamp value
  let metadata := account (laneInputs 9 3) 2
  let beforeM := #[constantWord 0,inputWord 28,inputWord 29,inputWord 30]
  let created := fun stamp value => kvPort (constantWord 22) (laneInputs 9 3) (inputWord 2) (key 0) stamp value
  let incoming := rootCreateRecord .createBirth (inputWord 4)
  let outgoing := rootCreateRecord .createInitcode (outputWord 0)
  let incoming := if transfers then incoming else
    (List.range 4).foldl (fun p i => p.set! (13+i) (constantWord 0)) incoming
  let outgoing := if transfers then outgoing else
    (List.range 4).foldl (fun p i => p.set! (13+i) (constantWord 0)) outgoing
  let mut receives := #[incoming,#[constantWord 21,inputWord 1,inputWord (if transfers then 42 else 32),constantWord 0],
    metadata (inputWord 31) beforeM,created (constantWord 0) zero]
  let mut sends := #[outgoing,#[constantWord 21,inputWord 1,outputWord 0,constantWord (if transfers then 4 else 2)],
    metadata (inputWord 4) #[constantWord 1,inputWord 28,inputWord 29,constantWord 1],
    created (inputWord 4) (key 1)]
  let (r0,s0) := rootFreshUndo (constantWord 0) (inputWord 4) 1 (laneOutputs 2 4) (key 2) beforeM
  let (r1,s1) := rootFreshUndo (constantWord 1) (inputWord 4) 1 (laneOutputs 6 4) (key 0) zero
  receives := receives ++ r0 ++ r1
  sends := sends ++ s0 ++ s1
  if transfers then
    let sender := account (laneInputs 6 3) 0
    let target := account (laneInputs 9 3) 0
    receives := receives ++ #[sender (inputWord 40) (laneInputs 32 4),target (inputWord 41) (laneInputs 36 4)]
    sends := sends ++ #[sender (inputWord 4) (laneOutputs 14 4),target (inputWord 4) (laneOutputs 18 4)]
    let (r2,s2) := rootFreshUndo (constantWord 2) (inputWord 4) 1 (laneOutputs 10 4) (key 0) (laneInputs 32 4)
    let (r3,s3) := rootFreshUndo (constantWord 3) (inputWord 4) 1 (laneOutputs 2 4) (key 0) (laneInputs 36 4)
    receives := receives ++ r2 ++ r3
    sends := sends ++ s2 ++ s3
  return {
    name := if transfers then "root_create_birth_value" else "root_create_birth_zero"
    circuit := ← lower (Array.replicate (if transfers then 43 else 33) 64) expression
    receives
    sends
    zeroOutputs := (Array.range (64*guards.length)).map (· + 64*ordinary.length) }

/-- Empty initcode allocates no buffer. Both code address and handle are
canonical zero; the constructor completion still consumes the actual halt. -/
def rootCreateInitcodeEmpty : Except String NamedCircuit := do
  let incoming := (rootCreateRecord .createInitcode (inputWord 4)).set! 20 (constantWord 0)
  let outgoing := (rootCreateRecord .frameInit (inputWord 4)).set! 20 (constantWord 0)
  return {
    name := "root_create_initcode_empty"
    circuit := ← lower (Array.replicate 27 64) (scalarInput 4)
    receives := #[incoming]
    sends := #[outgoing] }

/-- One immutable-input copy into a fresh RAM handle, then the existing
mode3 after-copy scanner. All copy/declaration/allocator obligations are
emitted here; no36 snapshot request and no second copy/hash is used. -/
def rootCreateInitcodeStart : Except String NamedCircuit := do
  let clock := scalarInput 4
  let length := scalarInput 19
  let ordinary := [add64 (scalarInput 27) (.const 1),add64 clock (.const 1),
    add64 (.shiftRight length (.const (5 : BitVec 8))) (zeroExtend (anyBit (.extract 0 5 length)) 63)]
  let guards := [carry clock,carry (scalarInput 27),zeroExtend (.un .not (anyBit (scalarInput 27))) 63,
    zeroExtend (.un .not (anyBit length)) 63]
  let ⟨_,expression⟩ := packWords (ordinary ++ guards)
  let outgoing := (rootCreateRecord .createCodeReady (inputWord 4)).set! 24 (inputWord 27)
    |>.set! 25 (inputWord 19)
  return {
    name := "root_create_initcode_start"
    circuit := ← lower (Array.replicate 28 64) expression
    receives := #[rootCreateRecord .createInitcode (inputWord 4),#[constantWord 27,inputWord 27]]
    sends := #[outgoing,#[constantWord 27,outputWord 0],
      #[constantWord 39,inputWord 1,inputWord 4,inputWord 27,inputWord 19,inputWord 4,constantWord 3],
      #[constantWord 17,inputWord 1,inputWord 4,outputWord 1,constantWord 2,inputWord 17,
        inputWord 18,inputWord 27,constantWord 0,inputWord 19,inputWord 19,constantWord 0],
      #[constantWord 5,constantWord 0,inputWord 1,inputWord 27,outputWord 2,constantWord (2^64-1)]]
    zeroOutputs := (Array.range (64*guards.length)).map (· + 64*ordinary.length) }

def rootCreateInitcodeJoin : Except String NamedCircuit := do
  let guards := [timestampGuard (scalarInput 4) (scalarInput 27)]
  let ⟨_,expression⟩ := packWords guards
  return {
    name := "root_create_initcode_join"
    circuit := ← lower (Array.replicate 28 64) expression
    receives := #[rootCreateRecord .createCodeReady (inputWord 4),
      #[constantWord 44,inputWord 1,inputWord 4,inputWord 27,inputWord 23,inputWord 19]]
    sends := #[rootCreateRecord .frameInit (inputWord 27)]
    zeroOutputs := Array.range 64 }

def rootCreationEntryWorkers : Except String (Array NamedCircuit) := do
  return #[← rootCreateSender,← rootCreateAddressJoin,← rootCreateTarget false,← rootCreateTarget true,
    ← rootCreateBirth false,← rootCreateBirth true,← rootCreateInitcodeEmpty,
    ← rootCreateInitcodeStart,← rootCreateInitcodeJoin]

end ZkEvm.Circuit
