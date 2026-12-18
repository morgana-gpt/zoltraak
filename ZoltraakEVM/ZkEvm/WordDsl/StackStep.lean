import ZkEvm.WordDsl

/-! Shared direct source for successful unary and binary stack opcodes.

An operation body declares its own arithmetic and exact pure-call interface.
The constructor appends packed gas/height updates, clock and PC increments,
successor fetch, timestamp checks and inline stack/code history metadata.
No operation is recognized from a legacy expression or component name.
-/
set_option autoImplicit false
namespace ZkEvm.WordDsl.StackStep

def word := Expr.word
def literal := Expr.literal
def named (name role : String) : NamedWord := ⟨name, role⟩
def instruction (name role : String) (operation : Operation) : Instruction :=
  ⟨#[named name role], operation⟩

/-- One EVM word represented by four little-endian 64-bit expressions. -/
structure Word256 where
  limb0 : Expr
  limb1 : Expr
  limb2 : Expr
  limb3 : Expr

def Word256.toArray (value : Word256) : Array Expr :=
  #[value.limb0, value.limb1, value.limb2, value.limb3]

def Word256.ofPrefix (registerPrefix : String) : Word256 :=
  ⟨word s!"{registerPrefix}_0", word s!"{registerPrefix}_1",
    word s!"{registerPrefix}_2", word s!"{registerPrefix}_3"⟩

def Word256.zero : Word256 := ⟨literal 0, literal 0, literal 0, literal 0⟩

def Word256.map (value : Word256) (transform : Expr → Expr) : Word256 :=
  ⟨transform value.limb0, transform value.limb1, transform value.limb2, transform value.limb3⟩

def Word256.zipWith (left right : Word256) (combine : Expr → Expr → Expr) : Word256 :=
  ⟨combine left.limb0 right.limb0, combine left.limb1 right.limb1,
    combine left.limb2 right.limb2, combine left.limb3 right.limb3⟩

def limbInputs (registerPrefix role : String) : Array NamedWord :=
  (Array.range 4).map fun index => named s!"{registerPrefix}_{index}"
    s!"{role}, little-endian limb {index}"

/-- Arithmetic is supplied explicitly, before shared bookkeeping. Result
expressions allocate no registers themselves. Pure-call arguments/results
and any additional history tuples are authored, never inferred from inputs.
-/
structure Body where
  extraInputs : Array NamedWord := #[]
  instructions : Array Instruction := #[]
  /-- Optional result computations depending on shared fields such as hot_next. -/
  afterBookkeeping : Array Instruction := #[]
  assertions : Array Assertion := #[]
  result : Word256
  calls : Array Call := #[]
  extraReceives : Array (Array Expr) := #[]
  extraSends : Array (Array Expr) := #[]

def memory (space : Nat) (owner index timestamp : Expr) (values : Word256) : Array Expr :=
  #[literal 1, literal space, owner, index, timestamp] ++ values.toArray

def control (dispatch clock pc hot : Expr) : Array Expr :=
  #[literal 2, dispatch, word "run", clock, word "frame", word "code", pc, hot, word "code_size"]

/-- The shared packed execution-control record, before resource payload inputs. -/
def executionInputs : Array NamedWord :=
  #[named "run" "Execution identifier",
    named "frame" "Current stack/RAM resource-owner identifier",
    named "code" "Current immutable-code resource-owner identifier",
    named "clock" "Current opcode timestamp",
    named "pc" "Next byte address to fetch",
    named "hot" "Packed remaining gas (32 bits), stack height (11 bits), paid memory extent (21 bits)",
    named "code_size" "Semantic code size"]

private def commonInputs (binary : Bool) : Array NamedWord :=
  executionInputs ++
    limbInputs "code_word" "Current padded 32-byte code block" ++
    limbInputs "stack_top" "Top EVM stack value" ++
    (if binary then limbInputs "stack_lower" "Second EVM stack value" else #[]) ++
    #[named "top_time" "Previous timestamp of the top stack cell"] ++
    (if binary then #[named "lower_time" "Previous timestamp of the second stack cell"] else #[]) ++
    #[named "code_time" "Previous timestamp of the code cell"]

private inductive ContinuationPolicy where
  | fetchedOpcode | completedNextFault
  deriving DecidableEq

private def continuationInstructions (continuation : ContinuationPolicy) : Array Instruction :=
  if continuation = .completedNextFault then #[
    instruction "completed_remaining_gas" "Real remaining gas discarded only after the completed opcode"
      (.slice (word "hot_next") 0 32)] else #[]

private def continuationMessage (continuation : ContinuationPolicy) : Array Expr :=
  if continuation = .completedNextFault then
    control (literal 65536) (word "clock_next") (word "pc_next")
      ((word "hot_next").xor (word "completed_remaining_gas"))
  else control (word "fetched") (word "clock_next") (word "pc_next") (word "hot_next")

private def build (binary : Bool) (name : String) (opcode gasCost : Expr) (body : Body)
    (continuation : ContinuationPolicy) : Source := Id.run do
  let heightCharge := if binary then 2 ^ 32 else 0
  -- The charge is integer addition because the low gas field and height
  -- decrement occupy disjoint bits. Dynamic gas costs are range constrained.
  let packedCharge := gasCost.xor (literal heightCharge)
  let instructions := body.instructions ++ #[
    instruction "clock_next" "Next opcode timestamp; overflow forbidden"
      (.add64 (word "clock") (literal 1) (some false)),
    instruction "pc_next" "Byte address after the successor fetch; overflow forbidden"
      (.add64 (word "pc") (literal 1) (some false)),
    instruction "hot_next" "Immediate gas charge and net stack-height update"
      (.sub64 (word "hot") packedCharge (some false)),
    instruction "successor_height" "Stack height after this opcode"
      (.slice (word "hot_next") 32 11),
    instruction "result_index" "Stack cell receiving the result; underflow forbidden"
      (.sub64 (word "successor_height") (literal 1) (some false)),
    instruction "pc_low" "Byte position within the padded code block"
      (.slice (word "pc") 0 5),
    instruction "fetched" "Successor opcode byte from the authenticated padded code block"
      (.codeByte (Word256.ofPrefix "code_word").toArray ((word "pc_low").xor (literal 31))),
    instruction "top_difference" "Strict previous top-cell timestamp subtraction"
      (.sub64 (word "top_time") (word "clock") (some true))] ++
    (if binary then #[instruction "lower_difference" "Strict previous second-cell timestamp subtraction"
      (.sub64 (word "lower_time") (word "clock") (some true))] else #[]) ++
    #[instruction "code_difference" "Strict previous code-cell timestamp subtraction"
      (.sub64 (word "code_time") (word "clock") (some true))] ++ body.afterBookkeeping ++
    continuationInstructions continuation
  let incomingCarries := ((word "hot").xor (packedCharge.xor (literal (2 ^ 64 - 1)))).xor (word "hot_next")
  let carryTaps := if binary then 2 ^ 32 + 2 ^ 43 else 2 ^ 32
  let heightBound := if binary then word "successor_height" else word "result_index"
  let mut assertions := body.assertions ++ #[
    Assertion.and64 incomingCarries (literal carryTaps) (literal carryTaps),
    Assertion.range heightBound 10]
  if !gasCost.terms.isEmpty || gasCost.constant ≥ 2 ^ 32 then
    assertions := assertions.push (.range gasCost 32)
  let codeIndex := ((word "pc").xor (word "pc_low")).scale (inverseBasisPower 5)
  let topIndex := if binary then word "successor_height" else word "result_index"
  let mut receives := #[
    control opcode (word "clock") (word "pc") (word "hot"),
    memory 3 (word "frame") topIndex (word "top_time") (Word256.ofPrefix "stack_top")]
  let mut sends := #[
    continuationMessage continuation,
    memory 3 (word "frame") topIndex (word "clock")
      (if binary then Word256.ofPrefix "stack_top" else body.result)]
  if binary then
    receives := receives.push (memory 3 (word "frame") (word "result_index")
      (word "lower_time") (Word256.ofPrefix "stack_lower"))
    sends := sends.push (memory 3 (word "frame") (word "result_index") (word "clock") body.result)
  receives := receives.push (memory 5 (word "code") codeIndex (word "code_time") (Word256.ofPrefix "code_word"))
  sends := sends.push (memory 5 (word "code") codeIndex (word "clock") (Word256.ofPrefix "code_word"))
  return {
    name
    inputs := commonInputs binary ++ body.extraInputs
    instructions, assertions
    outputs := body.result.toArray.mapIdx fun index value =>
      ⟨s!"result_limb_{index}", "EVM stack result, little-endian", value⟩
    receives := receives ++ body.extraReceives
    sends := sends ++ body.extraSends
    calls := body.calls }

/-- Binary body inputs use stack_top/stack_lower; two entries become one. -/
def binary (name : String) (opcode gasCost : Expr) (body : Body) : Source :=
  build true name opcode gasCost body .fetchedOpcode

/-- Unary body inputs use stack_top; the single entry is replaced in place. -/
def unary (name : String) (opcode gasCost : Expr) (body : Body) : Source :=
  build false name opcode gasCost body .fetchedOpcode

/-- Complete the unary operation, then clear gas and enter shared fault.
The supplied body must validate the actual fetched undefined byte, normally
in afterBookkeeping. This source factory is not a validity/permission flag. -/
def unaryCompletedNextFault (name : String) (opcode gasCost : Expr) (body : Body) : Source :=
  build false name opcode gasCost body .completedNextFault

/-- Push one value without consuming a stack entry. The old destination
cell is authenticated even though its previous value is overwritten.
-/
private def buildPush (name : String) (opcode : Expr) (gasCost : Nat) (body : Body)
    (continuation : ContinuationPolicy) : Source := Id.run do
  let heightCredit := 2 ^ 32 - gasCost
  let incomingGasCarry := if gasCost = 0 then 0 else 2 ^ 32
  let instructions := body.instructions ++ #[
    instruction "old_height" "Destination index from the packed execution record"
      (.slice (word "hot") 32 11),
    instruction "hot_next" "Immediate gas charge and one added stack entry"
      (.add64 (word "hot") (literal heightCredit) (some false)),
    instruction "clock_next" "Next opcode timestamp; overflow forbidden"
      (.add64 (word "clock") (literal 1) (some false)),
    instruction "pc_next" "Byte address after successor fetch; overflow forbidden"
      (.add64 (word "pc") (literal 1) (some false)),
    instruction "pc_low" "Byte position within the padded code block"
      (.slice (word "pc") 0 5),
    instruction "fetched" "Fetched successor opcode byte"
      (.codeByte (Word256.ofPrefix "code_word").toArray ((word "pc_low").xor (literal 31))),
    instruction "destination_difference" "Previous destination timestamp must be strictly earlier"
      (.sub64 (word "destination_time") (word "clock") (some true)),
    instruction "code_difference" "Previous code timestamp must be strictly earlier"
      (.sub64 (word "code_time") (word "clock") (some true))] ++ body.afterBookkeeping ++
    continuationInstructions continuation
  let incomingCarries := ((word "hot").xor (literal heightCredit)).xor (word "hot_next")
  let mut assertions := body.assertions ++ #[
    Assertion.range (word "old_height") 10,
    Assertion.and64 incomingCarries (literal (2 ^ 32 + 2 ^ 43)) (literal incomingGasCarry)]
  if gasCost ≥ 2 ^ 32 then assertions := assertions.push (.range (literal gasCost) 32)
  let codeIndex := ((word "pc").xor (word "pc_low")).scale (inverseBasisPower 5)
  return {
    name
    inputs := executionInputs ++ limbInputs "code_word" "Current padded code block" ++
      limbInputs "stack_destination" "Previous destination-cell value" ++ #[
        named "destination_time" "Previous timestamp of the destination stack cell",
        named "code_time" "Previous timestamp of the code cell"] ++ body.extraInputs
    instructions, assertions
    outputs := body.result.toArray.mapIdx fun index value =>
      ⟨s!"result_limb_{index}", "Pushed EVM word, little-endian", value⟩
    receives := #[control opcode (word "clock") (word "pc") (word "hot"),
      memory 3 (word "frame") (word "old_height") (word "destination_time") (Word256.ofPrefix "stack_destination"),
      memory 5 (word "code") codeIndex (word "code_time") (Word256.ofPrefix "code_word")] ++ body.extraReceives
    sends := #[continuationMessage continuation,
      memory 3 (word "frame") (word "old_height") (word "clock") body.result,
      memory 5 (word "code") codeIndex (word "clock") (Word256.ofPrefix "code_word")] ++ body.extraSends
    calls := body.calls }

/-- Push one value and dispatch the actual fetched successor opcode. -/
def push (name : String) (opcode : Expr) (gasCost : Nat) (body : Body) : Source :=
  buildPush name opcode gasCost body .fetchedOpcode

/-- Preserve the completed push and its actual histories before entering
shared fault. The body must validate that its fetched successor is undefined. -/
def pushCompletedNextFault (name : String) (opcode : Expr) (gasCost : Nat) (body : Body) : Source :=
  buildPush name opcode gasCost body .completedNextFault

end ZkEvm.WordDsl.StackStep
