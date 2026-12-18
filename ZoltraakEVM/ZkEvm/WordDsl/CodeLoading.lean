import ZkEvm.WordDsl.CodeScanner
import ZkEvm.WordDsl.CodeLoadingProtocol
import ZkEvm.WordDsl.CopyProtocol

/-! Direct code-object allocation and scan/declaration loops. Direct paths
declare private preimages; snapshot paths first use the real shared copy
protocol into a fresh RAM owner. These bodies do not authenticate a digest.
CodeFinalization owns the first-word property, zero tail and hash receipt.
-/
set_option autoImplicit false
namespace ZkEvm.WordDsl.CodeLoading
open StackStep CodeLoadingProtocol

private def jobInputs : Array NamedWord :=
  #[named "run" "Execution identifier",
    named "client_ticket" "Client's code-load request ticket",
    named "clock" "Current code-load timestamp",
    named "code_size" "Semantic code length, as a complete 64-bit byte count"]

/-- The once-only root token carries the final empty-property timestamp.
It does not grant a fresh owner or a separate empty ROM/bitmap declaration.
-/
def emptyAnchor : Source := {
  name := "code_empty_anchor"
  inputs := #[named "property_final_time" "Final timestamp promised for owner zero's zero property"]
  instructions := #[], assertions := #[], outputs := #[]
  receives := #[
    request (literal 0) (literal 0) (word "property_final_time") (literal 0)
      (literal 2) (literal 0) (literal 0),
    memory 7 (literal 0) (literal 0) (word "property_final_time") Word256.zero]
  sends := #[memory 7 (literal 0) (literal 0) (literal 0) Word256.zero] }

def empty (scanOnly : Bool) : Source := {
  name := if scanOnly then "code_load_scan_only_empty" else "code_load_empty"
  inputs := jobInputs.extract 0 3 ++ #[
    named "source_owner" "Ignored source owner of an empty request",
    named "source_address" "Ignored source address of an empty request"] ++
    (if scanOnly then #[] else #[named "mode" "Direct or hashed-snapshot mode, zero or one"])
  instructions := #[]
  assertions := if scanOnly then #[] else #[.range (word "mode") 1]
  outputs := #[]
  receives := #[request (word "run") (word "client_ticket") (word "clock") (literal 0)
    (if scanOnly then literal 3 else word "mode") (word "source_owner") (word "source_address")]
  sends := #[if scanOnly then scanReady (word "run") (word "client_ticket") (word "clock")
      (literal 0) (literal 0)
    else ready (word "run") (word "client_ticket") (word "clock")
      (literal 0) (literal 0) emptyDigest] }

/-- Snapshot modes are public 1 or 3; the direct mode is public zero. Each
actual allocation advances the same global owner frontier as frame/create.
-/
def start (snapshot : Bool) (scanOnly : Bool := false) : Source := Id.run do
  let mode := literal (if snapshot then if scanOnly then 3 else 1 else 0)
  let mut instructions := #[
    instruction "owner_next" "Checked global owner-frontier successor"
      (.add64 (word "handle") (literal 1) (some false)),
    instruction "owner_positive" "Owner zero is reserved for empty code"
      (.sub64 (word "handle") (literal 1) (some false)),
    instruction "size_minus_one" "A fresh code object has nonempty semantic code"
      (.sub64 (word "code_size") (literal 1) (some false))]
  let mut assertions := #[]
  if snapshot then
    instructions := instructions ++ #[
      instruction "clock_next" "Copy begins strictly after the allocation timestamp"
        (.add64 (word "clock") (literal 1) (some false)),
      instruction "source_end" "Exact source byte address plus semantic code length"
        (.add64 (word "source_address") (word "code_size") (some false)),
      instruction "size_bound" "Snapshot size at most the retained 49152-byte limit"
        (.sub64 (literal 49152) (word "code_size") (some false)),
      instruction "same_owner" "Canonical equality flag for source and fresh target owners"
        (.isZero64 ((word "source_owner").xor (word "handle"))),
      instruction "size_predecessor_low" "Low five bits for overflow-safe ceiling division"
        (.slice (word "size_minus_one") 0 5),
      instruction "word_limit" "ceil(size/32), without an overflowing size+31 operation"
        (.add64 (((word "size_minus_one").xor (word "size_predecessor_low")).scale
          (inverseBasisPower 5)) (literal 1) (some false))]
    assertions := #[.range (word "source_address") 26, .range (word "source_end") 26,
      .equal (word "same_owner") (literal 0)]
  let requestOwner := if snapshot then word "source_owner" else literal 0
  let requestAddress := if snapshot then word "source_address" else literal 0
  let mut sends := #[ownerFrontier (word "owner_next")]
  if snapshot then
    sends := sends ++ #[
      pendingCopy (word "run") (word "client_ticket") (word "handle") (word "code_size")
        (word "clock") mode,
      CopyProtocol.sliceCursor (word "run") (word "clock") (word "clock_next") (literal 0)
        (word "source_owner") (word "source_address") (word "handle") (literal 0)
        (word "code_size") (word "code_size") (literal 0),
      #[literal 5,literal 0,word "run",word "handle",word "word_limit",literal (2 ^ 64 - 1)]]
  else
    sends := sends.push (cursor (word "run") (word "client_ticket") (word "clock")
      (word "handle") (word "code_size") (literal 0) (word "code_size") (literal 0) mode)
  return {
    name := if snapshot then if scanOnly then "code_load_scan_only_snapshot" else "code_load_snapshot"
      else "code_load_direct"
    inputs := jobInputs ++ #[named "handle" "Globally fresh positive code owner"] ++
      (if snapshot then #[named "source_owner" "RAM owner supplying the snapshot",
        named "source_address" "Source RAM byte address, checked in 26 bits"] else #[])
    instructions, assertions, outputs := #[]
    receives := #[request (word "run") (word "client_ticket") (word "clock") (word "code_size")
      mode requestOwner requestAddress, ownerFrontier (word "handle")]
    sends }

/-- Exact pending-copy matching carries the canonical snapshot mode from
its producer. No new source argument is inferred from the physical frame.
-/
def afterCopy : Source := {
  name := "code_load_after_copy"
  inputs := #[named "run" "Execution identifier",named "client_ticket" "Client load ticket",
    named "handle" "Fresh snapshot owner from the pending-copy token",
    named "code_size" "Nonempty byte length from the pending-copy token",
    named "copy_ticket" "Ticket of this exact snapshot copy",
    named "clock" "Actual completion timestamp of the copy",
    named "mode" "Snapshot mode inherited through the exact pending-copy token"]
  instructions := #[instruction "copy_order" "Copy must complete strictly after its ticket"
    (.sub64 (word "copy_ticket") (word "clock") (some true))]
  assertions := #[], outputs := #[]
  receives := #[pendingCopy (word "run") (word "client_ticket") (word "handle") (word "code_size")
      (word "copy_ticket") (word "mode"),
    CopyProtocol.completion (word "run") (word "copy_ticket") (word "clock")]
  sends := #[cursor (word "run") (word "client_ticket") (word "clock") (word "handle")
    (word "code_size") (literal 0) (word "code_size") (literal 0) (word "mode")] }

/-- A scanner declares one ROM word and one bitmap word under its fresh
owner. Snapshot scanners additionally advance the actual copied RAM cell.
The endpoint timestamps are readonly promises, rather than input byte facts.
-/
def scanWord (snapshot padded : Bool) : Source := Id.run do
  let code := Word256.ofPrefix "code_word"
  let scan := CodeScanner.fragment "scan" code (word "initial_skip")
    (if padded then some (word "remaining") else none)
  let mode := if snapshot then word "mode" else literal 0
  let remainingNext := if padded then literal 0 else word "remaining_next"
  let mut instructions := scan.instructions ++ #[
    instruction "clock_next" "Next scanner timestamp; overflow forbidden"
      (.add64 (word "clock") (literal 1) (some false)),
    instruction "index_next" "Next semantic code-word index"
      (.add64 (word "index") (literal 1) (some false))]
  if !padded then
    instructions := instructions.push (instruction "remaining_next" "A full block consumes exactly 32 bytes"
      (.sub64 (word "remaining") (literal 32) (some false)))
  if snapshot then
    instructions := instructions.push (instruction "raw_order" "Copied RAM timestamp is strictly earlier"
      (.sub64 (word "raw_time") (word "clock") (some true)))
  let bitmap := Word256.mk scan.bitmap (literal 0) (literal 0) (literal 0)
  let mut receives := #[
    cursor (word "run") (word "client_ticket") (word "clock") (word "handle")
      (word "code_size") (word "index") (word "remaining") (word "initial_skip") mode,
    memory 5 (word "handle") (word "index") (word "rom_final_time") code,
    memory 1 (word "handle") (word "index") (word "bitmap_final_time") bitmap]
  let mut sends := #[
    cursor (word "run") (word "client_ticket") (word "clock_next") (word "handle")
      (word "code_size") (word "index_next") remainingNext scan.nextSkip mode,
    memory 5 (word "handle") (word "index") (literal 0) code,
    memory 1 (word "handle") (word "index") (literal 0) bitmap]
  if snapshot then
    receives := receives.push (memory 0 (word "handle") (word "index") (word "raw_time") code)
    sends := sends.push (memory 0 (word "handle") (word "index") (word "clock") code)
  return {
    name := s!"code_scan_{if snapshot then "snapshot" else "direct"}_{if padded then "partial" else "full"}"
    inputs := jobInputs ++ #[named "handle" "Fresh code owner",
      named "index" "Semantic code-word index, checked in 59 bits",
      named "remaining" "Bytes still to scan, including this block",
      named "initial_skip" "Carried PUSH-data countdown"] ++
      limbInputs "code_word" "Exact original bytes with canonical zero padding" ++
      scan.adviceInputs ++ #[named "rom_final_time" "Promised final timestamp of this readonly ROM word",
        named "bitmap_final_time" "Promised final timestamp of this readonly bitmap word"] ++
      (if snapshot then #[named "mode" "Snapshot mode inherited from the cursor",
        named "raw_time" "Previous timestamp of the copied RAM word"] else #[])
    instructions
    assertions := scan.assertions.push (.range (word "index") 59)
    outputs := #[], receives, sends }

def components : Array Source :=
  #[emptyAnchor, empty false, empty true, start false, start true, start true true, afterCopy] ++
    #[scanWord false false,scanWord false true,scanWord true false,scanWord true true]

end ZkEvm.WordDsl.CodeLoading
