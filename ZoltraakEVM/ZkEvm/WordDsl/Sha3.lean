import ZkEvm.WordDsl.StackStep
import ZkEvm.WordDsl.OpcodeDefined
import ZkEvm.WordDsl.CodeLoadingProtocol

/-! Real SHA3 (opcode 20) entry and digest resumption. Pending117 carries
packed control and a canonical performed bit. Requests32/completions34 keep
source namespace/owner/ticket bindings; no copy or extra padded RAM object
is introduced. Optimistic empty/within/grow entry authenticates the actual
stack and successor code, pays the complete price immediately, and uses an
actual memory_expand receipt for growth. Resume writes only the reserved
zero result cell and applies cached shared fault after the actual digest.
-/
set_option autoImplicit false
namespace ZkEvm.WordDsl.Sha3
open StackStep

private def pending (dispatch pc hot performed : Expr) : Array Expr :=
  #[literal 117,word "run",word "clock",dispatch,word "frame",word "code",pc,hot,
    word "code_size",performed]

private def hashRequest (address length : Expr) : Array Expr :=
  #[literal 32,word "run",word "clock",word "clock_next",literal 0,word "frame",address,length]

private def scalarWord (value : Expr) : Word256 := ⟨value,literal 0,literal 0,literal 0⟩

private def successorIndex : Expr :=
  ((word "pc").xor (word "pc_low")).scale (inverseBasisPower 5)

private def priceInstructions (length : Expr) : Array Instruction := #[
  instruction "rounded_length" "Complete low admitted byte count rounded upward before division"
    (.add64 length (literal 31) (some false)),
  instruction "priced_words" "ceil(byte length / 32), without truncating the rounded quantity"
    (.slice (word "rounded_length") 5 59),
  instruction "sixfold_words" "Exact six-gas word charge as two safe shifts and integer addition"
    (.add64 ((word "priced_words").scale 2) ((word "priced_words").scale 4) (some false)),
  instruction "opcode_price" "Actual SHA3 price: thirty plus six per complete rounded word"
    (.add64 (word "sixfold_words") (literal 30) (some false))]

inductive EntryMode where
  | empty | within | grow
  deriving DecidableEq

/-- Empty entry reads the zero length but no offset or RAM. Nonempty
optimistic stack ports bind literal-zero upper limbs before any scalar
interpretation. Growth binds the actual helper's returned extent directly
to the computed complete required extent, with no duplicate extent advice.
-/
def optimistic (mode : EntryMode) : Source := Id.run do
  let empty := mode = .empty
  let grow := mode = .grow
  let price := if empty then literal 30 else word "opcode_price"
  let charge := price.xor (literal (2 ^ 32))
  let defined := OpcodeDefined.fragment "successor" (word "fetched")
  let growthHot := ((word "hot_charged").xor (word "gas_after_price")).xor (word "memory_gas")
  let finalHot := if grow then growthHot.xor
      (((word "old_extent").xor (word "required_extent")).scale (2 ^ 43))
    else word "hot_charged"
  let incomingCarries := ((word "hot").xor (charge.xor (literal (2 ^ 64 - 1)))).xor (word "hot_charged")
  let mut inputs := executionInputs ++ limbInputs "code_word" "Actual padded successor-code block" ++ #[
    named "length_time" "Actual prior timestamp of the length/result stack cell",
    named "code_time" "Actual prior timestamp of the padded successor-code cell"]
  if !empty then
    inputs := inputs ++ #[named "offset" "Complete admitted nonempty byte offset; 26 bits",
      named "length" "Complete admitted nonempty byte count; 26 bits",
      named "offset_time" "Actual prior timestamp of the top offset stack cell"]
  if grow then inputs := inputs.push (named "memory_gas" "Actual remaining-gas return of memory_expand")
  let mut instructions := (if empty then #[] else priceInstructions (word "length")) ++ #[
    instruction "clock_next" "Timestamp after this actual opcode visit; overflow forbidden"
      (.add64 (word "clock") (literal 1) (some false)),
    instruction "pc_next" "Address after the authenticated successor fetch; overflow forbidden"
      (.add64 (word "pc") (literal 1) (some false)),
    instruction "hot_charged" "Immediate complete opcode price and net one-slot stack consumption"
      (.sub64 (word "hot") charge (some false)),
    instruction "height_next" "Actual post-opcode stack height from charged packed hot"
      (.slice (word "hot_charged") 32 11),
    instruction "result_index" "Actual length slot below the reserved-result height"
      (.sub64 (word "height_next") (literal 1) (some false)),
    instruction "pc_low" "Successor byte coordinate in its actual padded code word"
      (.slice (word "pc") 0 5),
    instruction "fetched" "Actual successor opcode byte in the canonical code convention"
      (.codeByte (Word256.ofPrefix "code_word").toArray ((word "pc_low").xor (literal 31))),
    instruction "length_time_order" "The actual length/result-cell timestamp strictly advances"
      (.sub64 (word "length_time") (word "clock") (some true)),
    instruction "code_time_order" "The actual successor-code timestamp strictly advances"
      (.sub64 (word "code_time") (word "clock") (some true))]
  if !empty then
    instructions := instructions ++ #[
      instruction "length_positive" "This successful nonempty conformation excludes zero length"
        (.sub64 (word "length") (literal 1) (some false)),
      instruction "offset_index" "Actual top offset slot immediately above the length/result slot"
        (.add64 (word "result_index") (literal 1) (some false)),
      instruction "offset_time_order" "The actual offset-cell timestamp strictly advances"
        (.sub64 (word "offset_time") (word "clock") (some true)),
      instruction "old_extent" "Previously paid memory extent, in 21-bit word units"
        (.slice (word "hot") 43 21),
      instruction "range_end" "Complete admitted byte end before rounding"
        (.add64 (word "offset") (word "length") (some false)),
      instruction "rounded_end" "Complete requested byte end rounded upward for word division"
        (.add64 (word "range_end") (literal 31) (some false)),
      instruction "required_extent" "Complete requested extent; no low-21 truncation"
        (.slice (word "rounded_end") 5 59)]
    if grow then
      instructions := instructions ++ #[
        instruction "growth_bound" "The required extent strictly exceeds the paid extent"
          (.sub64 (word "old_extent") (word "required_extent") (some true)),
        instruction "gas_after_price" "Actual gas available to the memory helper after paying SHA3"
          (.slice (word "hot_charged") 0 32)]
    else
      instructions := instructions.push (instruction "within_bound"
        "The complete requested extent is already paid"
        (.sub64 (word "old_extent") (word "required_extent") (some false)))
  let mut assertions := defined.assertions ++ #[
    .equal defined.isDefined (literal 1),
    .and64 incomingCarries (literal (2 ^ 32 + 2 ^ 43)) (literal (2 ^ 32 + 2 ^ 43)),
    .range (word "height_next") 10]
  if !empty then assertions := assertions ++ #[.range (word "offset") 26,.range (word "length") 26]
  let lengthBefore := if empty then Word256.zero else scalarWord (word "length")
  let mut receives := #[control (literal 0x20) (word "clock") (word "pc") (word "hot"),
    memory 3 (word "frame") (word "result_index") (word "length_time") lengthBefore,
    memory 5 (word "code") successorIndex (word "code_time") (Word256.ofPrefix "code_word")]
  let mut sends := #[
    memory 3 (word "frame") (word "result_index") (word "clock")
      (if empty then CodeLoadingProtocol.emptyDigest else Word256.zero),
    memory 5 (word "code") successorIndex (word "clock") (Word256.ofPrefix "code_word")]
  if !empty then
    receives := receives.push (memory 3 (word "frame") (word "offset_index") (word "offset_time")
      (scalarWord (word "offset")))
    sends := sends.push (memory 3 (word "frame") (word "offset_index") (word "clock")
      (scalarWord (word "offset")))
  if empty then
    sends := sends.push (control (word "fetched") (word "clock_next") (word "pc_next") finalHot)
  else
    sends := sends ++ #[hashRequest (word "offset") (word "length"),
      pending (word "fetched") (word "pc_next") finalHot (literal 1)]
  let calls : Array Call := if grow then #[{
      callee := "memory_expand"
      arguments := #[word "gas_after_price",word "old_extent"] ++
        (scalarWord (word "offset")).toArray ++ (scalarWord (word "length")).toArray
      results := #[word "memory_gas",word "required_extent"] }] else #[]
  return {
    name := s!"opcode_SHA3_0x20_{if empty then "empty" else if grow then "grow" else "within"}"
    inputs,instructions := instructions ++ defined.instructions,assertions,calls
    outputs := #[],receives,sends }

private structure MaskedHistory where
  instructions : Array Instruction
  receives : Array Expr
  sends : Array Expr
  maskedPayload : Word256

private def sameExpression (first second : Expr) : Bool :=
  first.constant == second.constant && first.terms.size == second.terms.size &&
    (first.terms.zip second.terms).all (fun (left,right) =>
      left.register == right.register && left.coefficient == right.coefficient)

/-- Static namespaces scale the active bit as an affine view. Every other
coordinate, including both timestamps, is masked; inactive tuples are
entirely zero. The caller supplies the order proof appropriate to its clock.
-/
private def maskedHistory (registerPrefix : String) (space : Nat) (owner index prior current active : Expr)
    (before after : Word256) : MaskedHistory := Id.run do
  let localWord := fun suffix => word s!"{registerPrefix}_{suffix}"
  let mut instructions := #[]
  for (field,value) in #[("owner",owner),("index",index),("prior",prior),("current",current)] do
    instructions := instructions.push (instruction s!"{registerPrefix}_{field}"
      s!"Whole-tuple {field} mask for {registerPrefix}" (.fieldMul active value))
  let mut beforeWords := #[]
  let mut afterWords := #[]
  for limb in [:4] do
    let a := before.toArray[limb]?.getD (literal 0)
    let b := after.toArray[limb]?.getD (literal 0)
    if a.terms.isEmpty && a.constant == 0 then beforeWords := beforeWords.push (literal 0)
    else
      instructions := instructions.push (instruction s!"{registerPrefix}_before_{limb}"
        "Masked actual history payload" (.fieldMul active a))
      beforeWords := beforeWords.push (localWord s!"before_{limb}")
    if sameExpression b a then afterWords := afterWords.push (beforeWords[limb]?.getD (literal 0))
    else if b.terms.isEmpty && b.constant == 0 then afterWords := afterWords.push (literal 0)
    else
      instructions := instructions.push (instruction s!"{registerPrefix}_after_{limb}"
        "Masked actual updated history payload" (.fieldMul active b))
      afterWords := afterWords.push (localWord s!"after_{limb}")
  return {
    instructions
    receives := #[active,active.scale space,localWord "owner",localWord "index",localWord "prior"] ++ beforeWords
    sends := #[active,active.scale space,localWord "owner",localWord "index",localWord "current"] ++ afterWords
    maskedPayload := ⟨beforeWords[0]?.getD (literal 0),beforeWords[1]?.getD (literal 0),
      beforeWords[2]?.getD (literal 0),beforeWords[3]?.getD (literal 0)⟩ }

private def exactOr (registerPrefix : String) (values : Array Expr) : Array Instruction × Expr := Id.run do
  let mut expression := values[0]?.getD (literal 0)
  let mut instructions := #[]
  for index in [1:values.size] do
    let value := values[index]?.getD (literal 0)
    let name := s!"{registerPrefix}_overlap_{index}"
    instructions := instructions.push (instruction name "Conjunction for the exact whole-word OR reduction"
      (.and64 expression value))
    expression := (expression.xor value).xor (word name)
  return (instructions,expression)

/-- One rare body covers source failure and a completed hash with an
undefined successor. The provisional scalar price uses low length bits;
successful memory_quote on the FULL authenticated words certifies those
bits are the complete admitted length before performed can become one.
Failed geometry never authorizes scalar truncation or memory growth.
-/
def pessimistic : Source := Id.run do
  let rawLength := Word256.ofPrefix "raw_length"
  let rawOffset := Word256.ofPrefix "raw_offset"
  let rawCode := Word256.ofPrefix "code_word"
  let base := word "base_active"
  let priced := word "price_active"
  let offsetActive := word "offset_active"
  let performed := word "performed"
  let (lengthOrInstructions,lengthOr) := exactOr "length" rawLength.toArray
  let quoteOffset := Word256.ofPrefix "quote_offset"
  let quoteCount := Word256.ofPrefix "quote_count"
  let lengthAccess := maskedHistory "length_access" 3 (word "frame") (word "length_index")
    (word "length_time") (word "clock") base rawLength rawLength
  let offsetAccess := maskedHistory "offset_access" 3 (word "frame") (word "offset_index")
    (word "offset_time") (word "clock") offsetActive rawOffset rawOffset
  let codeAccess := maskedHistory "code_access" 5 (word "code") successorIndex
    (word "code_time") (word "clock") performed rawCode rawCode
  let defined := OpcodeDefined.fragment "successor" (word "fetched")
  let finalHot := (((word "height_hot").xor (word "remaining_gas")).xor (word "performed_gas")).xor
    ((word "extent_change").scale (2 ^ 43))
  let mut instructions := #[
    instruction "remaining_gas" "Actual remaining gas from the packed opcode control"
      (.slice (word "hot") 0 32),
    instruction "height" "Actual full 11-bit stack-height field"
      (.slice (word "hot") 32 11),
    instruction "old_extent" "Actual paid memory extent from the packed opcode control"
      (.slice (word "hot") 43 21),
    instruction "length_low" "Low 26 length bits used provisionally until full memory-quote admission"
      (.slice rawLength.limb0 0 26),
    instruction "pc_low" "Successor byte coordinate; harmless when the code tuple is inactive"
      (.slice (word "pc") 0 5)] ++ priceInstructions (word "length_low") ++ #[
    instruction "base_gas_failed" "Canonical actual gas-below-thirty flag"
      (.lessThan #[word "remaining_gas"] #[literal 30]),
    instruction "stack_too_short" "Canonical actual height-below-two flag"
      (.lessThan #[word "height"] #[literal 2]),
    instruction "stack_too_tall" "Canonical actual height-above-1024 flag"
      (.lessThan #[literal 1024] #[word "height"]),
    instruction "stack_active" "Both actual stack bounds must hold before a length read"
      (.fieldMul ((word "stack_too_short").xor (literal 1)) ((word "stack_too_tall").xor (literal 1))),
    instruction "base_active" "Actual base gas and stack admission, without a trusted activity hint"
      (.fieldMul (word "stack_active") ((word "base_gas_failed").xor (literal 1))),
    instruction "price_failed" "Canonical gas-below-provisional-complete-word-price flag"
      (.lessThan #[word "remaining_gas"] #[word "opcode_price"]),
    instruction "price_active" "A memory quote can receive real operands only after base/price admission"
      (.fieldMul base ((word "price_failed").xor (literal 1)))] ++ lengthOrInstructions ++ #[
    instruction "length_is_zero" "Canonical zero flag for every bit of the actual full length word"
      (.isZero64 lengthOr),
    instruction "offset_active" "Empty or failed ranges do not read the unneeded offset cell"
      (.fieldMul priced ((word "length_is_zero").xor (literal 1))),
    instruction "gas_after_price" "Modular provisional gas difference; ignored whenever price admission fails"
      (.sub64 (word "remaining_gas") (word "opcode_price") none),
    instruction "quote_gas" "Only admitted provisional gas enters the actual quote receipt"
      (.fieldMul priced (word "gas_after_price"))]
  for limb in [:4] do
    instructions := instructions ++ #[
      instruction s!"quote_count_{limb}" "Full authenticated length argument for memory_quote, or zero when inactive"
        (.fieldMul priced (rawLength.toArray[limb]?.getD (literal 0))),
      instruction s!"quote_offset_{limb}" "Full authenticated nonempty offset argument for memory_quote, or zero when inactive"
        (.fieldMul offsetActive (rawOffset.toArray[limb]?.getD (literal 0)))]
  instructions := instructions ++ #[
    instruction "performed" "Real price admission and successful full-word memory quote determine completion"
      (.fieldMul priced ((word "memory_failed").xor (literal 1))),
    instruction "height_hot" "Consume one net stack slot only for a completed opcode"
      (.sub64 (word "hot") (performed.scale (2 ^ 32)) (some false)),
    instruction "extent_change" "Failed quotes preserve paid extent; successful quotes supply the actual new extent"
      (.fieldMul performed ((word "old_extent").xor (word "memory_extent"))),
    instruction "performed_gas" "Keep the actual charged gas on completion and clear it on genuine source failure"
      (.fieldMul performed (word "memory_gas")),
    instruction "length_index" "Actual length slot when admitted; no stack index is read when base admission fails"
      (.sub64 (word "height") (base.scale 2) (some false)),
    instruction "offset_index" "Actual top offset slot only when the offset read is required"
      (.sub64 (word "height") offsetActive (some false)),
    instruction "pc_next" "Only a completed operation advances the saved successor PC"
      (.add64 (word "pc") performed (some false)),
    instruction "clock_next" "Hash request follows the actual opcode timestamp"
      (.add64 (word "clock") (literal 1) (some false)),
    instruction "positive_clock" "Pessimistic visits start at a positive actual opcode timestamp"
      (.sub64 (word "clock") (literal 1) (some false))] ++
    lengthAccess.instructions ++ offsetAccess.instructions ++ codeAccess.instructions ++ #[
    instruction "length_time_order" "Masked actual length-cell timestamp strictly precedes this positive visit"
      (.sub64 (word "length_access_prior") (word "clock") (some true)),
    instruction "offset_time_order" "Masked actual offset-cell timestamp strictly precedes this positive visit"
      (.sub64 (word "offset_access_prior") (word "clock") (some true)),
    instruction "code_time_order" "Masked actual successor-code timestamp strictly precedes this positive visit"
      (.sub64 (word "code_access_prior") (word "clock") (some true)),
    instruction "fetched" "Only an authenticated completed successor code word reaches CodeByte"
      (.codeByte codeAccess.maskedPayload.toArray ((word "pc_low").xor (literal 31))),
    instruction "hash_address" "Only a performed admitted nonempty offset enters request32"
      (.fieldMul performed quoteOffset.limb0),
    instruction "hash_length" "Failed entry emits an actual empty hash request"
      (.fieldMul performed quoteCount.limb0)]
  let mut lengthAfter := #[]
  for limb in [:4] do
    instructions := instructions.push (instruction s!"reserved_length_{limb}"
      "Remove the actual old length only when reserving the performed result cell"
      (.fieldMul performed (rawLength.toArray[limb]?.getD (literal 0))))
    lengthAfter := lengthAfter.push
      ((lengthAccess.maskedPayload.toArray[limb]?.getD (literal 0)).xor (word s!"reserved_length_{limb}"))
  return {
    name := "opcode_SHA3_0x20_pessimistic"
    inputs := executionInputs ++ limbInputs "raw_offset" "Complete offset argument; inactive advice is not a history" ++
      limbInputs "raw_length" "Complete length argument; successful scalar use requires the actual quote" ++
      limbInputs "code_word" "Actual successor-code word when performed" ++ #[
      named "length_time" "Actual length-cell prior timestamp when base admission holds",
      named "offset_time" "Actual offset-cell prior timestamp when nonempty price admission holds",
      named "code_time" "Actual successor-code prior timestamp only when performed",
      named "memory_gas" "Actual memory_quote gas return",
      named "memory_extent" "Actual memory_quote extent return, including failed-geometry compatibility values",
      named "memory_failed" "Actual canonical memory_quote failure return"]
    instructions := instructions ++ defined.instructions
    assertions := defined.assertions ++ #[.range (word "memory_failed") 1,
      .fieldMul performed defined.isDefined (literal 0)]
    calls := #[{
      callee := "memory_quote"
      arguments := #[word "quote_gas",word "old_extent"] ++ quoteOffset.toArray ++ quoteCount.toArray
      results := #[word "memory_gas",word "memory_extent",word "memory_failed"] }]
    outputs := #[]
    receives := #[control (literal 0x20) (word "clock") (word "pc") (word "hot"),
      lengthAccess.receives,offsetAccess.receives,codeAccess.receives]
    sends := #[hashRequest (word "hash_address") (word "hash_length"),
      pending (literal 65536) (word "pc_next") finalHot performed,
      lengthAccess.sends.extract 0 5 ++ lengthAfter,offsetAccess.sends,codeAccess.sends] }

/-- Digest completion joins the exact Pending117 and namespace-zero/frame
completion34. The unused stack tuple is wholly zero when performed=0.
Cached shared fault clears gas only after an actual performed digest write.
-/
def resume : Source := Id.run do
  let performed := word "performed"
  let dispatchResidue := (word "dispatch").xor ((word "dispatch_is_fault").scale 65536)
  let result := Word256.ofPrefix "digest"
  let record := maskedHistory "result_history" 3 (word "frame") (word "result_index")
    (word "hash_ticket") (word "completion_clock") performed Word256.zero result
  return {
    name := "helper_SHA3_0x20_resume"
    inputs := #[
      named "run" "Execution identifier owning the suspended SHA3",
      named "hash_ticket" "Original uniquely owned SHA3 opcode timestamp",
      named "dispatch" "Actual cached successor byte or shared fault",
      named "frame" "Current frame and exact RAM hash source owner",
      named "code" "Current immutable-code owner",
      named "pc" "Saved actual successor PC",
      named "hot" "Saved packed gas, reserved height and paid extent",
      named "code_size" "Actual code size carried through the suspended opcode",
      named "performed" "Canonical bit that the opcode completed and reserved its zero result",
      named "completion_clock" "Actual completion34 timestamp"] ++ limbInputs "digest" "Actual EVM-order completion digest"
    instructions := #[
      instruction "height" "Reserved-result height from the saved packed control"
        (.slice (word "hot") 32 11),
      instruction "result_index" "Performed results use height minus one; inactive indices remain harmless"
        (.sub64 (word "height") performed (some false)),
      instruction "completion_order" "The real completion strictly follows the original opcode ticket"
        (.sub64 (word "hash_ticket") (word "completion_clock") (some true)),
      instruction "clock_next" "Successor control follows the actual digest write"
        (.add64 (word "completion_clock") (literal 1) (some false)),
      instruction "dispatch_is_fault" "Canonical shared-fault bit of the saved dispatch"
        (.slice (word "dispatch") 16 1),
      instruction "resumed_hot" "Keep all packed fields; clear gas only for cached shared fault"
        (.and64 (word "hot") ((literal (2 ^ 64 - 1)).xor
          ((word "dispatch_is_fault").scale (2 ^ 32 - 1))))] ++ record.instructions
    assertions := #[.range performed 1,.range dispatchResidue 8,
      .fieldMul (word "dispatch_is_fault") dispatchResidue (literal 0),
      .range (word "result_history_index") 10]
    outputs := #[]
    receives := #[
      #[literal 117,word "run",word "hash_ticket",word "dispatch",word "frame",word "code",word "pc",
        word "hot",word "code_size",performed],
      #[literal 34,word "run",word "hash_ticket",word "completion_clock"] ++ result.toArray ++
        #[literal 0,word "frame"],record.receives]
    sends := #[control (word "dispatch") (word "clock_next") (word "pc") (word "resumed_hot"),record.sends] }

def components : Array Source :=
  #[optimistic .empty,optimistic .within,optimistic .grow,pessimistic,resume]

end ZkEvm.WordDsl.Sha3
