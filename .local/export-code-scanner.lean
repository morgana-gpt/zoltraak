import ZkEvm.WordDsl.CodeScanner

open ZkEvm.WordDsl ZkEvm.WordDsl.StackStep

def standalone (padded : Bool) : Source := Id.run do
  let scan := CodeScanner.fragment "scan" (Word256.ofPrefix "code_word") (word "initial_skip")
    (if padded then some (word "live_count") else none)
  return {
    name := if padded then "code_scanner_partial_fragment" else "code_scanner_full_fragment"
    inputs := limbInputs "code_word" "Original code bytes with canonical zero padding" ++
      #[named "initial_skip" "PUSH-data countdown carried from the preceding code block"] ++
      scan.adviceInputs ++ (if padded then #[named "live_count" "Nonempty partial code length, one through 31 bytes"] else #[])
    instructions := scan.instructions, assertions := scan.assertions
    outputs := #[⟨"bitmap", "Bit i marks a live JUMPDEST at code byte i", scan.bitmap⟩,
      ⟨"next_skip", "Carried PUSH-data countdown after the block", scan.nextSkip⟩]
    receives := #[], sends := #[] }

def main (arguments : List String) : IO Unit := do
  match arguments with
  | [path] => IO.FS.writeFile path ((Lean.toJson #[
      standalone false, standalone true]).compress ++ "\n")
  | _ => throw (IO.userError "expected an output path")
