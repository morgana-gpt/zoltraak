import ZkEvm.WordDsl.ArithmeticLibrary
import ZkEvm.WordDsl.Memory
import ZkEvm.WordDsl.Control
import ZkEvm.WordDsl.Stack

def main (arguments : List String) : IO Unit := do
  let sources := (ZkEvm.WordDsl.ArithmeticLibrary.components.push ZkEvm.WordDsl.Memory.grow) ++
    ZkEvm.WordDsl.Control.components ++ ZkEvm.WordDsl.Stack.components
  let text := (Lean.toJson sources).compress ++ "\n"
  match arguments with
  | [] => IO.print text
  | [path] => IO.FS.writeFile path text
  | _ => throw (IO.userError "usage: export-word-dsl [output.json]")
