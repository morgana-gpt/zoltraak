import ZkEvm.WordDsl.WordWindow
open ZkEvm.WordDsl ZkEvm.WordDsl.StackStep
private def windowSource (q : Fin 4) : Source := Id.run do
  let body := WordWindow.fragment "window" (Word256.ofPrefix "first") (Word256.ofPrefix "second") (word "offset") q
  return {
    name := s!"word_window_{q.val}"
    inputs := limbInputs "first" "First word in byte order" ++ limbInputs "second" "Second word in byte order" ++ #[named "offset" "Byte offset below 32"]
    instructions := body.instructions, assertions := body.assertions
    outputs := body.result.toArray.mapIdx fun i value => ⟨s!"result_{i}", "Byte-window result", value⟩
    sends := #[], receives := #[] }
def main : IO Unit :=
  IO.FS.writeFile "/home/codex/work/lean-agents/word-arithmetic-migration/.local/window-sources.json"
    ((Lean.toJson ((#[(0 : Fin 4),1,2,3]).map windowSource)).compress ++ "\n")
