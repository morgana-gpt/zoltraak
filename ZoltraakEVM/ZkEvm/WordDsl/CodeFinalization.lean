import ZkEvm.WordDsl.CodeLoadingProtocol

/-! Job-level code properties, padded execution tail, and actual hash-receipt
adapter. A finalizer reads the first ROM word once instead of duplicating
first-word/rest-word scanners. Hashing covers exactly the original N bytes.
No hash result is computed or authenticated by an opaque source predicate.
-/
set_option autoImplicit false
namespace ZkEvm.WordDsl.CodeFinalization
open StackStep CodeLoadingProtocol

private def propertyInstructions : Array Instruction := #[
  instruction "delegation_prefix" "First three code bytes in EVM byte order"
    (.slice (word "first_word_3") 40 24),
  instruction "delegation_prefix_matches" "Canonical EF0100 prefix equality flag"
    (.isZero64 ((word "delegation_prefix").xor (literal 0xef0100))),
  instruction "delegation_size_matches" "Canonical code-size-equals-23 flag"
    (.isZero64 ((word "code_size").xor (literal 23))),
  instruction "is_delegation" "Canonical 23-byte delegation-designation flag"
    (.fieldMul (word "delegation_prefix_matches") (word "delegation_size_matches")),
  instruction "target_low_bottom" "Low 56 bits of the low target limb"
    (.slice (word "first_word_1") 8 56),
  instruction "target_low_top" "High eight bits of the low target limb"
    (.slice (word "first_word_2") 0 8),
  instruction "target_middle_bottom" "Low 56 bits of the middle target limb"
    (.slice (word "first_word_2") 8 56),
  instruction "target_middle_top" "High eight bits of the middle target limb"
    (.slice (word "first_word_3") 0 8),
  instruction "target_high" "High 32 bits of the 160-bit target address"
    (.slice (word "first_word_3") 8 32),
  instruction "designated_low" "Low target limb, zero outside a delegation designation"
    (.fieldMul (word "is_delegation")
      ((word "target_low_bottom").xor ((word "target_low_top").scale (2 ^ 56)))),
  instruction "designated_middle" "Middle target limb, zero outside a delegation designation"
    (.fieldMul (word "is_delegation")
      ((word "target_middle_bottom").xor ((word "target_middle_top").scale (2 ^ 56)))),
  instruction "designated_high" "High target bits, zero outside a delegation designation"
    (.fieldMul (word "is_delegation") (word "target_high"))]

private def delegationProperty : Word256 :=
  ⟨word "designated_low", word "designated_middle",
    (word "designated_high").xor ((word "is_delegation").scale (2 ^ 32)), literal 0⟩

/-- The final cursor's size/index/countdown are inherited from the real scan
chain. The finalizer adds the first-word property and two zero-tail pairs.
For an unaligned size the q pair cancels at timestamp zero, rather than
declaring the already existing partial word again.
-/
def done (scanOnly : Bool) : Source := Id.run do
  let mode := if scanOnly then literal 3 else word "mode"
  let first := Word256.ofPrefix "first_word"
  let tailIndex := ((word "code_size").xor (word "size_low")).scale (inverseBasisPower 5)
  let mut sends := #[
    memory 5 (word "handle") (literal 0) (word "clock") first,
    memory 5 (word "handle") tailIndex (literal 0) Word256.zero,
    memory 5 (word "handle") (word "tail_next") (literal 0) Word256.zero,
    memory 7 (word "handle") (literal 0) (literal 0) delegationProperty]
  if scanOnly then
    sends := sends.push (scanReady (word "run") (word "client_ticket") (word "clock_next")
      (word "handle") (word "code_size"))
  else
    sends := sends ++ #[
      pendingHash (word "run") (word "client_ticket") (word "handle") (word "code_size")
        (word "clock_next"),
      hashRequest (word "run") (word "clock_next") (word "clock_next")
        (word "handle") (word "code_size")]
  return {
    name := if scanOnly then "code_scan_only_done" else "code_scan_done"
    inputs := #[named "run" "Execution identifier",named "client_ticket" "Client's load ticket",
      named "clock" "Actual completed-scan timestamp",named "handle" "Fresh code owner",
      named "code_size" "Original nonempty semantic byte length",
      named "final_index" "Final semantic word index carried by the completed scan cursor",
      named "final_skip" "Final PUSH countdown, possibly nonzero for truncated data"] ++
      limbInputs "first_word" "First execution-ROM word read once for the delegation property" ++ #[
      named "first_time" "Previous timestamp of the first ROM word",
      named "property_final_time" "Promised final timestamp of the delegation property",
      named "tail_final_time" "Final q-word timestamp, zero for an unaligned size",
      named "tail_next_final_time" "Promised final timestamp of the always-new q+1 zero word"] ++
      (if scanOnly then #[] else #[named "mode" "Hashed direct/snapshot mode, zero or one"])
    instructions := propertyInstructions ++ #[
      instruction "clock_next" "Timestamp after the job-level first-word read"
        (.add64 (word "clock") (literal 1) (some false)),
      instruction "first_order" "First ROM read strictly advances its actual history"
        (.sub64 (word "first_time") (word "clock") (some true)),
      instruction "size_low" "Residual byte count in the final semantic word"
        (.slice (word "code_size") 0 5),
      instruction "aligned_size" "Canonical whole-word-aligned size flag"
        (.isZero64 (word "size_low")),
      instruction "tail_next" "q+1 computed in words; it may require 60 bits"
        (.add64 tailIndex (literal 1) (some false))]
    assertions := #[.fieldMul ((word "aligned_size").xor (literal 1))
      (word "tail_final_time") (literal 0)] ++
      (if scanOnly then #[] else #[.range (word "mode") 1])
    outputs := #[]
    receives := #[
      cursor (word "run") (word "client_ticket") (word "clock") (word "handle")
        (word "code_size") (word "final_index") (literal 0) (word "final_skip") mode,
      memory 5 (word "handle") (literal 0) (word "first_time") first,
      memory 5 (word "handle") tailIndex (word "tail_final_time") Word256.zero,
      memory 5 (word "handle") (word "tail_next") (word "tail_next_final_time") Word256.zero,
      memory 7 (word "handle") (literal 0) (word "property_final_time") delegationProperty]
    sends }

/-- This consumes a genuine hash completion token bound to namespace 5 and
the pending fresh owner. The accelerator/backend that produces the receipt
and the client's authenticated expected-hash check remain separate sources.
-/
def hashComplete : Source := {
  name := "code_load_hash_complete"
  inputs := #[named "run" "Execution identifier",named "client_ticket" "Client's load ticket",
    named "handle" "Fresh code owner bound in both pending job and hash completion",
    named "code_size" "Original positive byte count, also the manifest key",
    named "hash_ticket" "Exact ticket and start timestamp of the pending hash",
    named "clock" "Actual hash completion timestamp"] ++
    limbInputs "digest" "Digest returned by the actual hash-completion receipt" ++
    #[named "manifest_final_time" "Promised final timestamp of the immutable code manifest"]
  instructions := #[instruction "hash_order" "Hash completion must follow its starting ticket"
    (.sub64 (word "hash_ticket") (word "clock") (some true))]
  assertions := #[], outputs := #[]
  receives := #[
    pendingHash (word "run") (word "client_ticket") (word "handle") (word "code_size") (word "hash_ticket"),
    hashCompletion (word "run") (word "hash_ticket") (word "clock") (word "handle") (Word256.ofPrefix "digest"),
    manifest (word "handle") (word "code_size") (word "manifest_final_time") (Word256.ofPrefix "digest")]
  sends := #[ready (word "run") (word "client_ticket") (word "clock") (word "handle")
      (word "code_size") (Word256.ofPrefix "digest"),
    manifest (word "handle") (word "code_size") (literal 0) (Word256.ofPrefix "digest")] }

def components : Array Source := #[done false,done true,hashComplete]

end ZkEvm.WordDsl.CodeFinalization
