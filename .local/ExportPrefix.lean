import ZkEvm.WordDsl.BytePrefix
open ZkEvm.WordDsl ZkEvm.WordDsl.StackStep
private def prefixSource : Source := Id.run do
  let body := BytePrefix.fragment "prefix" (word "count")
  return {
    name := "prefix_fixture"
    inputs := #[named "count" "Byte count, saturated at 32"]
    instructions := body.instructions, assertions := body.assertions
    outputs := body.result.toArray.mapIdx fun i value => ⟨s!"result_{i}", "Byte prefix", value⟩
    sends := #[], receives := #[]
    callable := some ⟨"prefix_fixture", #[word "count"]⟩
    returns := body.result.toArray }
def main : IO Unit :=
  IO.FS.writeFile "/home/codex/work/lean-agents/word-arithmetic-migration/.local/prefix-source.json"
    ((Lean.toJson #[prefixSource]).compress ++ "\n")
