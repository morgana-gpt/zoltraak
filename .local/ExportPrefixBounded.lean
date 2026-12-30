import ZkEvm.WordDsl.BytePrefix
open ZkEvm.WordDsl ZkEvm.WordDsl.StackStep
def main : IO Unit := do
  let body := BytePrefix.boundedFragment "prefix" (word "count")
  let source : Source := {
    name := "bounded_prefix_fixture"
    inputs := #[named "count" "Checked prefix count in 0..32"]
    instructions := body.instructions, assertions := body.assertions
    outputs := body.result.toArray.mapIdx fun i v => ⟨s!"mask_{i}", "Bounded prefix mask limb", v⟩
    receives := #[], sends := #[]
    callable := some ⟨"bounded_prefix_fixture", #[word "count"]⟩
    returns := body.result.toArray }
  IO.FS.writeFile "/home/codex/work/lean-agents/word-arithmetic-migration/.local/prefix-bounded-source.json"
    ((Lean.toJson #[source]).compress ++ "\n")
