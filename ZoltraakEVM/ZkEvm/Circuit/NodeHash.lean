import ZkEvm.Circuit.Rlp

/-! Hash one bounded trie-node buffer with actual Keccak calls. The
sponge state is explicit. Each full step reads five immutable words.
Node bytes use little-endian limbs within the dedicated node namespace. -/
set_option autoImplicit false
namespace ZkEvm.Circuit
open Std.Tactic.BVDecide

/-- Convert one little-endian Keccak lane to its big-endian digest limb.
The four digest limbs are also reversed below to obtain EVM low-limb-first. -/
def nodeHashByteSwap (value : BVExpr 64) : BVExpr 64 :=
  (List.range 8).foldl (fun result byte => .bin result .xor
    (.un (.rotateLeft (8 * byte)) (zeroExtend (.extract (8 * (7-byte)) 8 value) 56))) (.const 0)

def nodeHashControl (offset clock : PortWord) (lanes : Array PortWord) : Array PortWord :=
  #[constantWord 10,inputWord 0,inputWord 1,inputWord 2,offset,clock,inputWord 5] ++
    #[inputWord 6,inputWord 7,inputWord 8,inputWord 9] ++ lanes

def laneInputs (first count : Nat) : Array PortWord :=
  (Array.range count).map (fun i => inputWord (first + i))

def laneOutputs (first count : Nat) : Array PortWord :=
  (Array.range count).map (fun i => outputWord (first + i))

/-- Input words 0–9 are node metadata, 10–34 old lanes, 35–54
buffer words, 55–59 old timestamps and 60–84 new lanes. -/
def nodeHashFull (alignment : Fin 4) : Except String NamedCircuit := do
  let lanes := (List.range 25).map fun i =>
    if i < 17 then BVExpr.bin (scalarInput (10 + i)) .xor (scalarInput (35 + alignment.val + i))
    else scalarInput (10 + i)
  let nextOffset := add64 (scalarInput 3) (scalarConstant 136)
  let ordinary := lanes ++ [nextOffset, add64 (scalarInput 4) (scalarConstant 1)] ++
    (List.range 5).map (fun i =>
      add64 (.shiftRight (scalarInput 3) (.const (5 : BitVec 8))) (scalarConstant i))
  let guards := [
    borrow (scalarConstant 532) (scalarInput 2),
    borrow (scalarConstant 532) (scalarInput 3),
    borrow (scalarInput 2) nextOffset,
    .bin (.bin (scalarInput 3) .and (scalarConstant 31)) .xor (scalarConstant (8 * alignment.val)),
    borrow (scalarInput 4) (scalarConstant 1), carry (scalarInput 4)] ++
    (List.range 5).map (fun i => timestampGuard (scalarInput (55 + i)) (scalarInput 4))
  let ⟨_, expr⟩ := packWords (ordinary ++ guards)
  let circuit ← lower (Array.replicate 85 64) expr
  let oldLanes := laneInputs 10 25
  let newLanes := laneInputs 60 25
  let mut sends := #[nodeHashControl (outputWord 25) (outputWord 26) newLanes]
  let mut receives := #[nodeHashControl (inputWord 3) (inputWord 4) oldLanes]
  for i in [:5] do
    let value := laneInputs (35 + 4 * i) 4
    sends := sends.push (copyMemory (constantWord 20) (inputWord 1)
      (outputWord (27 + i)) (inputWord 4) value)
    receives := receives.push (copyMemory (constantWord 20) (inputWord 1)
      (outputWord (27 + i)) (inputWord (55 + i)) value)
  return {
    name := s!"node_hash_full_{8 * alignment.val}"
    circuit
    zeroOutputs := (Array.range (64 * guards.length)).map (· + 64 * ordinary.length)
    sends
    receives
    calls := #[⟨"keccak_f", laneOutputs 0 25, newLanes⟩] }

def nodeHashFinal (alignment : Fin 4) : Except String NamedCircuit := do
  let remaining := scalarSubtract (scalarInput 2) (scalarInput 3)
  let base := BVExpr.shiftRight (scalarInput 3) (.const (5 : BitVec 8))
  let active := (List.range 5).map fun i =>
    let starts := BVExpr.shiftLeft (add64 base (scalarConstant i)) (.const (5 : BitVec 8))
    let pastEnd := .extract 0 1 (borrow (scalarInput 2) (add64 starts (scalarConstant 1)))
    let nonempty := nonzero64 remaining
    zeroExtend (.bin nonempty .and (.un .not pastEnd)) 63
  let ordinary := remaining :: add64 (scalarInput 4) (scalarConstant 1) ::
    (List.range 5).map (fun i => add64 base (scalarConstant i)) ++ active
  let guards := [
    borrow (scalarConstant 532) (scalarInput 2),
    borrow (scalarInput 2) (scalarInput 3),
    borrow (scalarConstant 135) remaining,
    .bin (.bin (scalarInput 3) .and (scalarConstant 31)) .xor (scalarConstant (8 * alignment.val)),
    carry (scalarInput 4), borrow (scalarInput 4) (scalarConstant 1)] ++
    ((List.range 5).map fun i => BVExpr.bin
      (timestampGuard (scalarInput (55 + i)) (scalarInput 4))
      .and (bitMask (.extract 0 1 (active.getD i (.const 0))))) ++
    (List.range 4).map (fun i => .bin (scalarInput (6 + i)) .xor
      (nodeHashByteSwap (scalarInput (63 - i))))
  let ⟨_, expr⟩ := packWords (ordinary ++ guards)
  let circuit ← lower (Array.replicate 64 64) expr
  let oldLanes := laneInputs 10 25
  let newLanes := laneInputs 60 4
  -- Carry the complete authenticated hash claim; tickets need not be unique.
  let mut sends := #[#[constantWord 11,inputWord 0,inputWord 5,inputWord 1,inputWord 2,outputWord 1] ++
    laneInputs 6 4]
  let mut receives := #[nodeHashControl (inputWord 3) (inputWord 4) oldLanes]
  for i in [:5] do
    let value := laneInputs (35 + 4 * i) 4
    -- Inactive visits cancel an identical pair. Only the timestamp
    -- needs selection, rather than every word of the memory tuple.
    let nextStamp := PortWord.select (7 + i) (inputWord 4) (inputWord (55 + i))
    sends := sends.push
      (copyMemory (constantWord 20) (inputWord 1) (outputWord (2 + i)) nextStamp value)
    receives := receives.push
      (copyMemory (constantWord 20) (inputWord 1) (outputWord (2 + i)) (inputWord (55 + i)) value)
  return {
    name := s!"node_hash_final_{8 * alignment.val}"
    circuit
    zeroOutputs := (Array.range (64 * guards.length)).map (· + 64 * ordinary.length)
    sends
    receives
    calls := #[⟨"keccak_final", oldLanes ++ laneInputs (35 + alignment.val) 17 ++ #[outputWord 0], newLanes⟩] }

/-- Scalars are run, global next owner, caller ticket, byte size and four
expected EVM low-limb-first digest limbs. Global27 allocates a nonzero owner;
the fresh buffer has its own clock starting at1, independent of caller clocks. -/
def nodeHashStart : Except String NamedCircuit := do
  let limit := BVExpr.shiftRight
    (add64 (scalarInput 3) (scalarConstant 31)) (.const (5 : BitVec 8))
  let ordinary := [add64 (scalarInput 1) (scalarConstant 1), limit]
  let guards := [carry (scalarInput 1), borrow (scalarInput 1) (scalarConstant 1),
    borrow (scalarInput 3) (scalarConstant 1),
    borrow (scalarConstant 532) (scalarInput 3)]
  let ⟨_, expr⟩ := packWords (ordinary ++ guards)
  let circuit ← lower (Array.replicate 8 64) expr
  let initial := #[constantWord 10,inputWord 0,inputWord 1,inputWord 3,
    constantWord 0,constantWord 1,inputWord 2] ++ laneInputs 4 4 ++
    Array.replicate 25 (constantWord 0)
  return {
    name := "node_hash_start"
    circuit
    zeroOutputs := (Array.range (64 * guards.length)).map (· + 128)
    receives := #[
      #[constantWord 12,inputWord 0,inputWord 2] ++ laneInputs 4 4,
      #[constantWord 27,inputWord 1]]
    sends := #[
      #[constantWord 27,outputWord 0],
      initial,
      #[constantWord 5,constantWord 20,inputWord 0,inputWord 1,outputWord 1,
        constantWord (2^64-1)]] }

/-- Node buffers contain at most seventeen words. Five-bit indices
suffice. Their closing timestamp is the largest scalar timestamp, so
no per-row timestamp comparison is needed. -/
def declareNodeWords (count : Fin 9) : Except String NamedCircuit := do
  let mut widths := #[64,64,64,64,64]
  for _ in [:count.val] do widths := widths ++ #[64,64,256]
  let key := fun row => BVExpr.extract 0 5 (scalarInput (5 + 3 * row))
  let cursor : BVExpr 5 := .extract 0 5 (scalarInput 2)
  let limit : BVExpr 5 := .extract 0 5 (scalarInput 3)
  let one : BVExpr 5 := .const 1
  let last := if count.val = 0 then cursor else .bin (key (count.val - 1)) .add one
  let subtracts := fun a b : BVExpr 5 => zeroExtend
    (.extract 5 1 (sub (zeroExtend a 1) (zeroExtend b 1))) 63
  let mut guards := [subtracts (.const 17) limit, subtracts limit one]
  for i in [:count.val] do
    let before := if i = 0 then cursor else BVExpr.bin (key (i - 1)) .add one
    guards := guards ++ [subtracts (key i) before,
      subtracts (sub limit one) (key i)]
  let ⟨_, expr⟩ := packWords (zeroExtend last 59 :: guards)
  let circuit ← lower widths expr
  let control := fun cursorWord => #[constantWord 4,constantWord 20,inputWord 0,inputWord 1,
    cursorWord,inputWord 3,constantWord (2^64-1)]
  let mut sends := #[control (outputWord 0)]
  let mut receives := #[control (inputWord 2)]
  let mut zeroInputs := (Array.range 59).map (· + 2 * 64 + 5) ++
    (Array.range 59).map (· + 3 * 64 + 5)
  for i in [:count.val] do
    let word := 5 + 6 * i
    zeroInputs := zeroInputs ++ (Array.range 59).map (· + word * 64 + 5)
    let value := laneInputs (word + 2) 4
    sends := sends.push (copyMemory (constantWord 20) (inputWord 1) (inputWord word) (constantWord 0) value)
    receives := receives.push (copyMemory (constantWord 20) (inputWord 1) (inputWord word) (inputWord (word + 1)) value)
  return {
    name := s!"declare_node_{count.val}"
    circuit
    zeroInputs
    zeroOutputs := (Array.range (64 * guards.length)).map (· + 64)
    sends
    receives }

def nodeHashWorkers : Except String (Array NamedCircuit) := do
  let mut result := #[← nodeHashStart]
  result := result.push (← declareAnchor 20)
  for count in List.finRange 9 do
    if count.val > 0 then result := result.push (← declareNodeWords count)
  for alignment in List.finRange 4 do
    if alignment.val < 3 then result := result.push (← nodeHashFull alignment)
    result := result.push (← nodeHashFinal alignment)
  return result

def nodeHashComponents : Except String (Array NamedCircuit) := do
  return (← trieComponents) ++ (← nodeHashWorkers)

end ZkEvm.Circuit
