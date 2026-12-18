import ZkEvm.WordDsl.StackStep

/-! Stateless nonce, gas and normalized fee arithmetic for transaction admission.
The caller must bind these fields and byte/list counts to the actual envelope.
This helper neither parses a transaction nor authenticates its sender/account.
The fixed gas policy is Osaka: a transaction gas limit at most 2^24, while
the execution representation continues to use its existing 32-bit gas field.
-/
set_option autoImplicit false
namespace ZkEvm.WordDsl.TransactionHeader
open StackStep

/-- All callers constrain count to 24 bits. The greatest shift is fourteen,
so these field-affine powers are exact integer shifts, without reduction.
The sums themselves use integer addition with checked outgoing carry. -/
private def constantCharge (registerPrefix : String) (count : Expr) (powers : Array Nat) :
    Array Instruction × Expr := Id.run do
  let mut instructions := #[]
  let mut sum := literal 0
  for index in [:powers.size] do
    let name := s!"{registerPrefix}_{index}"
    instructions := instructions.push (instruction name
      s!"Exact integer partial sum for {registerPrefix}"
      (.add64 sum (count.scale (2 ^ powers[index]!)) (some false)))
    sum := word name
  return (instructions,sum)

private def limbs (registerPrefix role : String) : Array NamedWord :=
  (Array.range 4).map (fun index =>
    named s!"{registerPrefix}_{index}" s!"{role}, little-endian limb {index}")

private def vectorInstruction (registerPrefix role : String) (operation : Operation) : Instruction :=
  ⟨limbs registerPrefix role,operation⟩

/-- Arithmetic contract given decoded fields and complete byte/list counts.
Legacy fixed-price envelopes normalize both fee caps to their gas price.
Envelope type/chain/signature and stateful affordability are separate checks.
In particular, calldata floor gas is checked against the original limit;
it is not subtracted instead of intrinsic gas from the execution budget. -/
def arithmetic : Source := Id.run do
  let fee := (Word256.ofPrefix "fee_cap").toArray
  let priority := (Word256.ofPrefix "priority_cap").toArray
  let baseFee := (Word256.ofPrefix "base_fee").toArray
  let countNames := #["data_zero_bytes","data_nonzero_bytes","access_addresses",
    "access_storage_keys","authorization_count"]
  let inputs := #[
    named "nonce" "Decoded unsigned transaction nonce, before any account update",
    named "gas_limit" "Complete original transaction gas limit; no low-bit projection",
    named "block_available_gas" "Actual block gas available before this transaction",
    named "data_zero_bytes" "Complete zero-byte count of the signed transaction data",
    named "data_nonzero_bytes" "Complete nonzero-byte count of the signed transaction data",
    named "access_addresses" "Ordered access-list address count, including duplicates",
    named "access_storage_keys" "Ordered access-list storage-key count, including duplicates",
    named "authorization_count" "Full authorization-list count, including invalid/duplicate entries",
    named "is_creation" "Canonical flag for an envelope with no destination"] ++
    limbs "fee_cap" "Normalized maximum fee per execution gas" ++
    limbs "priority_cap" "Normalized priority fee cap" ++
    limbs "base_fee" "Actual block base fee per execution gas"
  let (addressInstructions,addressCharge) :=
    constantCharge "access_address_charge" (word "access_addresses") #[11,8,6,5]
  let (keyInstructions,keyCharge) :=
    constantCharge "access_key_charge" (word "access_storage_keys") #[10,9,8,6,5,3,2]
  let (authorizationInstructions,authorizationCharge) :=
    constantCharge "authorization_charge" (word "authorization_count") #[14,13,8,7,5,3]
  let mut instructions := addressInstructions ++ keyInstructions ++ authorizationInstructions ++ #[
    instruction "nonce_successor" "Reject nonce 2^64-1 instead of wrapping its successor"
      (.add64 (word "nonce") (literal 1) (some false)),
    instruction "transaction_gas_cap_margin" "Osaka permits gas_limit = 2^24 exactly"
      (.sub64 (literal (2 ^ 24)) (word "gas_limit") (some false)),
    instruction "block_gas_margin" "The complete transaction limit fits the actual block budget"
      (.sub64 (word "block_available_gas") (word "gas_limit") (some false)),
    instruction "data_tokens" "Zero bytes plus four times nonzero bytes, with full counts"
      (.add64 (word "data_zero_bytes") ((word "data_nonzero_bytes").scale 4) (some false)),
    instruction "calldata_length" "Actual byte length implied by the complete data counts"
      (.add64 (word "data_zero_bytes") (word "data_nonzero_bytes") (some false)),
    instruction "creation_length" "Check the initcode cap only for contract-creation envelopes"
      (.fieldMul (word "is_creation") (word "calldata_length")),
    instruction "initcode_size_margin" "Creation initcode is at most 49,152 bytes"
      (.sub64 (literal 49152) (word "creation_length") (some false)),
    instruction "rounded_initcode_length" "Complete length rounded upward for 32-byte word pricing"
      (.add64 (word "calldata_length") (literal 31) (some false)),
    instruction "initcode_words" "ceil(calldata_length / 32), before creation selection"
      (.slice (word "rounded_initcode_length") 5 59),
    instruction "creation_charge" "32,000 gas plus two gas per initcode word"
      (.add64 (literal 32000) ((word "initcode_words").scale 2) (some false)),
    instruction "selected_creation_charge" "Creation charge is zero for ordinary destinations"
      (.fieldMul (word "is_creation") (word "creation_charge")),
    instruction "intrinsic_data" "21,000 gas plus four gas per complete calldata token"
      (.add64 (literal 21000) ((word "data_tokens").scale 4) (some false)),
    instruction "intrinsic_addresses" "Add the exact 2,400-gas address-list charge"
      (.add64 (word "intrinsic_data") addressCharge (some false)),
    instruction "intrinsic_keys" "Add the exact 1,900-gas storage-key charge"
      (.add64 (word "intrinsic_addresses") keyCharge (some false)),
    instruction "intrinsic_authorizations" "Charge 25,000 for every authorization tuple"
      (.add64 (word "intrinsic_keys") authorizationCharge (some false)),
    instruction "intrinsic_gas" "Complete intrinsic charge including any initcode charge"
      (.add64 (word "intrinsic_authorizations") (word "selected_creation_charge") (some false)),
    instruction "floor_data_charge" "Ten gas per calldata token, using integer addition"
      (.add64 ((word "data_tokens").scale 8) ((word "data_tokens").scale 2) (some false)),
    instruction "calldata_floor_gas" "21,000 plus the complete calldata floor charge"
      (.add64 (literal 21000) (word "floor_data_charge") (some false)),
    instruction "floor_gas_margin" "Original limit must separately cover the calldata floor"
      (.sub64 (word "gas_limit") (word "calldata_floor_gas") (some false)),
    instruction "execution_gas" "Root budget is original limit minus intrinsic gas"
      (.sub64 (word "gas_limit") (word "intrinsic_gas") (some false)),
    instruction "fee_cap_below_base" "Full 256-bit maximum-fee comparison against block base fee"
      (.lessThan fee baseFee),
    instruction "priority_exceeds_cap" "Full 256-bit priority-versus-maximum-fee comparison"
      (.lessThan fee priority),
    vectorInstruction "fee_headroom" "Maximum fee less block base fee, without semantic underflow"
      (.addChain fee baseFee true),
    instruction "priority_is_smaller" "Choose min(priority cap, maximum fee minus base fee)"
      (.lessThan priority (Word256.ofPrefix "fee_headroom").toArray)]
  for index in [:4] do
    instructions := instructions.push (instruction s!"tip_difference_{index}"
      s!"Select actual priority headroom, limb {index}"
      (.fieldMul (word "priority_is_smaller")
        ((word s!"priority_cap_{index}").xor (word s!"fee_headroom_{index}"))))
  let tip := (Array.range 4).map (fun index =>
    (word s!"fee_headroom_{index}").xor (word s!"tip_difference_{index}"))
  instructions := instructions.push (vectorInstruction "effective_price"
    "Base fee plus selected tip; the validated fee cap excludes overflow"
    (.addChain baseFee tip false))
  let values := #[word "nonce_successor",word "execution_gas",word "intrinsic_gas",
    word "calldata_floor_gas",word "calldata_length"] ++
    (Word256.ofPrefix "effective_price").toArray
  return {
    name := "helper_transaction_header_fee_gas"
    inputs,instructions
    assertions := countNames.map (fun name => Assertion.range (word name) 24) ++ #[
      .range (word "is_creation") 1,
      .equal (word "fee_cap_below_base") (literal 0),
      .equal (word "priority_exceeds_cap") (literal 0)]
    outputs := #[
      ⟨"nonce_successor","Successor for the later actual irreversible nonce update",word "nonce_successor"⟩,
      ⟨"execution_gas","Root execution budget after actual intrinsic charge",word "execution_gas"⟩,
      ⟨"intrinsic_gas","Complete intrinsic gas",word "intrinsic_gas"⟩,
      ⟨"calldata_floor_gas","Floor retained for eventual transaction settlement",word "calldata_floor_gas"⟩,
      ⟨"calldata_length","Complete signed-data byte length",word "calldata_length"⟩] ++
      (Array.range 4).map (fun index =>
        ⟨s!"effective_price_{index}",s!"Actual execution gas price, limb {index}",word s!"effective_price_{index}"⟩)
    receives := #[],sends := #[]
    callable := some ⟨"transaction_header_fee_gas",inputs.map (fun input => word input.name)⟩
    returns := values }

def components : Array Source := #[arithmetic]

end ZkEvm.WordDsl.TransactionHeader
