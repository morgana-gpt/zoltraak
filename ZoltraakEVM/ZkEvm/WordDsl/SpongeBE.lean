import ZkEvm.WordDsl.StackStep
import ZkEvm.WordDsl.CodeLoadingProtocol

/-! Keccak-256 absorption over actual RAM/input/ROM histories. Cursor 118
carries 25 BE lanes in x + 5y order. Request32/completion34 keep their
existing source-bound interfaces; LE cursor33 is untouched. Normalization
uses one shared residual-byte funnel per block. Every inactive history is
wholly zero, and only its masked payload may enter the funnel. Ethereum
padding uses suffix 01 and final byte 80. The BE permutation owns hidden
midpoints in the compiler, never in these source packets.
-/
set_option autoImplicit false
namespace ZkEvm.WordDsl.SpongeBE
open StackStep

private def headerInputs : Array NamedWord := #[
  named "run" "Execution identifier owning the hash request",
  named "hash_ticket" "Unique request ticket inherited from the actual client",
  named "clock" "Current absorption timestamp",
  named "source_space" "Admitted source namespace: RAM zero, immutable input two or code ROM five",
  named "source_owner" "Actual source resource owner",
  named "source_address" "Complete current byte address",
  named "remaining" "Complete remaining byte count"]

private def lanes : Array Expr := (Array.range 25).map fun lane => word s!"sponge_lane_{lane}"
private def laneInputs : Array NamedWord := (Array.range 25).map fun lane =>
  named s!"sponge_lane_{lane}" s!"BE sponge lane {lane}, in x + 5y order"

private def request (length : Expr) : Array Expr :=
  #[literal 32,word "run",word "hash_ticket",word "clock",word "source_space",
    word "source_owner",word "source_address",length]

private def cursor (clock address remaining : Expr) (state : Array Expr) : Array Expr :=
  #[literal 118,word "run",word "hash_ticket",clock,word "source_space",
    word "source_owner",address,remaining] ++ state

private def completion (clock : Expr) (digest : Word256) : Array Expr :=
  #[literal 34,word "run",word "hash_ticket",clock] ++ digest.toArray ++
    #[word "source_space",word "source_owner"]

private def digest : Word256 :=
  ⟨word "permuted_lane_3",word "permuted_lane_2",word "permuted_lane_1",word "permuted_lane_0"⟩

private def permute (input : Array Expr) : Instruction :=
  ⟨(Array.range 25).map (fun lane => named s!"permuted_lane_{lane}" s!"Actual BE Keccak-f output lane {lane}"),
    .keccakFBE input⟩

private def nextLanes : Array Expr := (Array.range 25).map fun lane => word s!"permuted_lane_{lane}"

/-- Empty requests read no source and preserve the namespace/owner binding. -/
def beginEmpty : Source := {
  name := "keccak_be_begin_empty"
  inputs := headerInputs.filter (fun input => input.name != "remaining")
  instructions := #[],assertions := #[],outputs := #[]
  receives := #[request (literal 0)]
  sends := #[completion (word "clock") CodeLoadingProtocol.emptyDigest] }

/-- Complete address+length and namespace admission precede every source read. -/
def beginNonempty : Source := {
  name := "keccak_be_begin_nonempty"
  inputs := headerInputs
  instructions := #[
    instruction "nonempty_length" "The actual requested length is positive"
      (.sub64 (word "remaining") (literal 1) (some false)),
    instruction "range_end" "Complete byte end, with 64-bit overflow forbidden"
      (.add64 (word "source_address") (word "remaining") (some false)),
    instruction "positive_clock" "Nonempty source reads begin at a positive actual timestamp"
      (.sub64 (word "clock") (literal 1) (some false)),
    instruction "namespace_product" "First two roots of the exact allowed source-namespace set"
      (.fieldMul (word "source_space") ((word "source_space").xor (literal 2)))]
  assertions := #[.fieldMul (word "namespace_product")
    ((word "source_space").xor (literal 5)) (literal 0)]
  outputs := #[]
  receives := #[request (word "remaining")]
  sends := #[cursor (word "clock") (word "source_address") (word "remaining")
    (Array.replicate 25 (literal 0))] }

private structure SourceCells where
  inputs : Array NamedWord := #[]
  instructions : Array Instruction := #[]
  receives : Array (Array Expr) := #[]
  sends : Array (Array Expr) := #[]
  payloads : Array Word256 := #[]

/-- Optional cells mask all nine tuple coordinates, reusing the four masked
payload words in the data path. Masked prior time is zero when inactive;
its strict comparison remains valid because a nonempty job has positive
clock. No MAX-valued inactive timestamp or payload becomes a hidden read.
-/
private def sourceCells (count mandatory : Nat) (activity : Nat → Expr) : SourceCells := Id.run do
  let base := ((word "source_address").xor (word "address_low_five")).scale (inverseBasisPower 5)
  let mut result : SourceCells := {}
  for cell in [:count] do
    let registerPrefix := s!"source_cell_{cell}"
    let localWord := fun suffix => word s!"{registerPrefix}_{suffix}"
    let raw := Word256.ofPrefix registerPrefix
    let index := if cell = 0 then base else localWord "index"
    let prior := localWord "time"
    result := {result with inputs := result.inputs ++ limbInputs registerPrefix s!"Actual source cell {cell}" ++
      #[named s!"{registerPrefix}_time" s!"Actual previous timestamp for source cell {cell}"]}
    if cell != 0 then
      result := {result with instructions := result.instructions.push (instruction s!"{registerPrefix}_index" "Exact successive physical source-cell index"
          (.add64 base (literal cell) (some false)))}
    if cell < mandatory then
      result := {result with
        instructions := result.instructions.push (instruction s!"{registerPrefix}_time_order"
          "Actual mandatory source read strictly advances its timestamp"
          (.sub64 prior (word "clock") (some true)))
        receives := result.receives.push (#[literal 1,word "source_space",word "source_owner",index,prior] ++ raw.toArray)
        sends := result.sends.push (#[literal 1,word "source_space",word "source_owner",index,word "clock"] ++ raw.toArray)
        payloads := result.payloads.push raw}
    else
      let active := activity cell
      let components := #[
        ("space",word "source_space"),("owner",word "source_owner"),("masked_index",index),
        ("prior_time",prior),("current_time",word "clock")] ++
        (Array.range 4).map (fun limb => (s!"payload_{limb}",raw.toArray[limb]?.getD (literal 0)))
      for (field,value) in components do
        result := {result with instructions := result.instructions.push (instruction s!"{registerPrefix}_{field}" s!"Whole-tuple mask for optional source cell {cell}: {field}"
            (.fieldMul active value))}
      let payload : Word256 :=
        ⟨localWord "payload_0",localWord "payload_1",localWord "payload_2",localWord "payload_3"⟩
      result := {result with
        instructions := result.instructions.push (instruction s!"{registerPrefix}_time_order"
          "Masked actual source timestamp precedes this positive job timestamp"
          (.sub64 (localWord "prior_time") (word "clock") (some true)))
        receives := result.receives.push (#[active,localWord "space",localWord "owner",localWord "masked_index",localWord "prior_time"] ++ payload.toArray)
        sends := result.sends.push (#[active,localWord "space",localWord "owner",localWord "masked_index",localWord "current_time"] ++ payload.toArray)
        payloads := result.payloads.push payload}
  return result

private structure Window where
  instructions : Array Instruction
  values : Array Expr

/-- Network-order BE words form one little-endian shift chain in reverse.
The single fill word is the following network word, and results are reversed
back to rate-lane order. The amount is the checked residual byte coordinate.
-/
private def normalize (payloads : Array Word256) (width : Nat) (wholeWords : Fin 4) : Window := Id.run do
  let stream := payloads.flatMap (fun payload => payload.toArray.reverse)
  let wordAt := fun index => stream[index]?.getD (literal 0)
  let values := (Array.range width).map fun position => wordAt (wholeWords.val + width - 1 - position)
  let results := (Array.range width).map (fun position => named s!"window_result_{position}"
      s!"Shared funnel result {position} in reverse network order") ++
    #[named "window_mask" "One mask shared by the complete BE absorption window"] ++
    (Array.range width).map (fun position => named s!"window_retained_{position}"
      s!"Retained funnel input {position}") ++
    #[named "window_fill" "Retained following network word for the boundary funnel"]
  return {
    instructions := #[⟨results,.shiftChain64 values ((word "address_byte_in_limb").scale 8) .left
      (some (wordAt (wholeWords.val + width)))⟩]
    values := (Array.range width).map fun lane => word s!"window_result_{width - 1 - lane}" }

private def alignmentInstructions : Array Instruction := #[
  instruction "address_low_five" "Complete byte coordinate inside the first 32-byte source cell"
    (.slice (word "source_address") 0 5),
  instruction "address_byte_in_limb" "Residual byte coordinate inside the checked public limb alignment"
    (.slice (word "source_address") 0 3)]

private def alignmentAssertion (wholeWords : Fin 4) : Assertion :=
  .equal (word "address_low_five")
    ((literal (8 * wholeWords.val)).xor (word "address_byte_in_limb"))

private def absorb (rate : Array Expr) : Array Expr :=
  (Array.range 25).map fun lane =>
    (lanes[lane]?.getD (literal 0)).xor (rate[lane]?.getD (literal 0))

/-- Four checked whole-limb conformations replace 32 byte-alignment bodies. -/
def full (wholeWords : Fin 4) : Source := Id.run do
  let sixth := wholeWords.val = 3
  let count := if sixth then 6 else 5
  let activity := fun cell => if cell = 5 then (word "address_byte_is_zero").xor (literal 1) else literal 1
  let cells := sourceCells count 5 activity
  let window := normalize cells.payloads 17 wholeWords
  let extra := if sixth then #[instruction "address_byte_is_zero"
    "The sixth source cell is active exactly for a nonzero residual byte offset"
    (.isZero64 (word "address_byte_in_limb"))] else #[]
  return {
    name := s!"keccak_be_full_word_alignment_{wholeWords.val}"
    inputs := headerInputs ++ laneInputs ++ cells.inputs
    instructions := alignmentInstructions ++ #[
      instruction "remaining_next" "Consume exactly 136 actual message bytes; underflow forbidden"
        (.sub64 (word "remaining") (literal 136) (some false)),
      instruction "address_next" "Advance the complete source byte address without overflow"
        (.add64 (word "source_address") (literal 136) (some false)),
      instruction "clock_next" "The next cursor timestamp follows all actual reads"
        (.add64 (word "clock") (literal 1) (some false))] ++ extra ++ cells.instructions ++ window.instructions ++
      #[permute (absorb window.values)]
    assertions := #[alignmentAssertion wholeWords]
    outputs := #[]
    receives := #[cursor (word "clock") (word "source_address") (word "remaining") lanes] ++ cells.receives
    sends := #[cursor (word "clock_next") (word "address_next") (word "remaining_next") nextLanes] ++ cells.sends }

inductive TailBucket where
  | short | medium | long
  deriving DecidableEq

private def TailBucket.lower : TailBucket → Nat
  | .short => 1 | .medium => 33 | .long => 65
private def TailBucket.upper : TailBucket → Nat
  | .short => 32 | .medium => 64 | .long => 135
private def TailBucket.width : TailBucket → Nat
  | .short => 4 | .medium => 8 | .long => 17
private def TailBucket.complete : TailBucket → Nat
  | .short => 0 | .medium => 4 | .long => 8
private def TailBucket.label : TailBucket → String
  | .short => "one_to_32" | .medium => "33_to_64" | .long => "65_to_135"

/-- Tail bounds certify every folded complete/absent lane. The lane count
is the exact affine quotient of remaining with its checked low bits cleared.
Padding adds no committed power and no explicit byte reversal.
-/
def tail (bucket : TailBucket) (wholeWords : Fin 4) : Source := Id.run do
  let width := bucket.width
  let count := if bucket = .short then 2 else if bucket = .medium then 3
    else if wholeWords.val = 3 then 6 else 5
  let mandatory := if bucket = .short then 1 else if bucket = .medium then 2 else 3
  let activity := fun cell => word s!"source_cell_{cell}_active"
  let cells := sourceCells count mandatory activity
  let window := normalize cells.payloads width wholeWords
  let mut activities := #[]
  for cell in [mandatory:count] do
    activities := activities.push (instruction s!"source_cell_{cell}_active"
      "Exact source-cell activity from the complete requested byte span"
      (.lessThan #[literal (32 * cell)] #[word "source_span"]))
  let wholeLaneCount := ((word "remaining").xor (word "tail_bytes_in_lane")).scale (inverseBasisPower 3)
  let fullFlag := fun lane => if lane < bucket.complete then literal 1
    else if lane >= bucket.upper / 8 then literal 0 else word s!"tail_full_lane_{lane}"
  let registerPrefix := (literal (2 ^ 64 - 1)).xor (word "tail_partial_low_complement")
  let mut padding := #[
    instruction "tail_bytes_in_lane" "Checked remaining byte coordinate modulo eight"
      (.slice (word "remaining") 0 3),
    instruction "tail_full_lane_mask" "Exact low prefix of complete message lanes"
      (.mask64 wholeLaneCount .lowPrefix),
    instruction "tail_partial_low_complement" "Complement of the BE partial-byte prefix mask"
      (.mask64 ((word "tail_bytes_in_lane").scale 8) .leftRetained)]
  for lane in [bucket.complete:bucket.upper / 8] do
    padding := padding.push (instruction s!"tail_full_lane_{lane}"
      s!"Canonical complete-message flag for rate lane {lane}"
      (.slice (word "tail_full_lane_mask") lane 1))
  let mut rate := Array.replicate 17 (literal 0)
  for lane in [:width] do
    let data := window.values[lane]?.getD (literal 0)
    if lane < bucket.complete then
      rate := rate.set! lane data
    else
      let previous := if lane = 0 then literal 1 else fullFlag (lane - 1)
      let boundary := previous.xor (fullFlag lane)
      let partialMask := word s!"tail_partial_lane_{lane}"
      let mask := ((fullFlag lane).scale (2 ^ 64 - 1)).xor partialMask
      padding := padding ++ #[
        instruction s!"tail_partial_lane_{lane}" s!"One BE partial mask at rate boundary lane {lane}"
          (.fieldMul boundary registerPrefix),
        instruction s!"tail_data_lane_{lane}" s!"Only actual requested bytes survive at rate lane {lane}"
          (.and64 data mask)]
      let suffix := (boundary.scale (2 ^ 56)).xor
        (partialMask.scale (coefficientMultiply (inverseBasisPower 8) 3))
      rate := rate.set! lane ((word s!"tail_data_lane_{lane}").xor suffix)
  if width < 17 then
    rate := rate.set! width ((fullFlag (width - 1)).scale (2 ^ 56))
  rate := rate.set! 16 ((rate[16]?.getD (literal 0)).xor (literal 0x80))
  return {
    name := s!"keccak_be_tail_{bucket.label}_word_alignment_{wholeWords.val}"
    inputs := headerInputs ++ laneInputs ++ cells.inputs
    instructions := #[
      instruction "tail_lower_bound" "Complete remaining length is within this public tail bucket"
        (.sub64 (word "remaining") (literal bucket.lower) (some false)),
      instruction "tail_upper_bound" "No high remaining-length bits are discarded before the upper bound"
        (.sub64 (literal bucket.upper) (word "remaining") (some false)),
      instruction "clock_next" "Completion follows this tail's actual source reads"
        (.add64 (word "clock") (literal 1) (some false))] ++ alignmentInstructions ++ #[
      instruction "source_span" "Complete requested span within the first physical source-cell coordinate"
        (.add64 (word "address_low_five") (word "remaining") (some false))] ++
      activities ++ cells.instructions ++ window.instructions ++ padding ++ #[permute (absorb rate)]
    assertions := #[alignmentAssertion wholeWords]
    outputs := #[]
    receives := #[cursor (word "clock") (word "source_address") (word "remaining") lanes] ++ cells.receives
    sends := #[completion (word "clock_next") digest] ++ cells.sends }

/-- Exact-rate messages require this separate padding permutation. -/
def zeroTail : Source := {
  name := "keccak_be_tail_zero_data"
  inputs := (headerInputs.filter (fun input => input.name != "remaining")) ++ laneInputs
  instructions := #[
    instruction "clock_next" "Completion follows the required zero-data padding permutation"
      (.add64 (word "clock") (literal 1) (some false)),
    permute (absorb ((Array.replicate 17 (literal 0)).set! 0 (literal (2 ^ 56)) |>.set! 16 (literal 0x80)))]
  assertions := #[],outputs := #[]
  receives := #[cursor (word "clock") (word "source_address") (literal 0) lanes]
  sends := #[completion (word "clock_next") digest] }

def components : Array Source := Id.run do
  let alignments : Array (Fin 4) := #[0,1,2,3]
  let mut result := #[beginEmpty,beginNonempty]
  for alignment in alignments do result := result.push (full alignment)
  for bucket in #[TailBucket.short,.medium,.long] do
    for alignment in alignments do result := result.push (tail bucket alignment)
  return result.push zeroTail

end ZkEvm.WordDsl.SpongeBE
