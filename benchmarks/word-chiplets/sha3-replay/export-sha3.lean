import ZkEvm.WordDsl.SpongeBE
import ZkEvm.WordDsl.Sha3
import ZkEvm.WordDsl.Comparison
import ZkEvm.WordDsl.Control
import ZkEvm.WordDsl.Memory

def main (arguments : List String) : IO Unit := do
  let sources := ZkEvm.WordDsl.SpongeBE.components ++ ZkEvm.WordDsl.Sha3.components ++
    #[ZkEvm.WordDsl.Comparison.isZero,ZkEvm.WordDsl.Control.halt false,
      ZkEvm.WordDsl.Control.halt true] ++ ZkEvm.WordDsl.Memory.components
  match arguments with
  | [path] => IO.FS.writeFile path ((Lean.toJson sources).compress ++ "\n")
  | _ => throw (IO.userError "expected an output path")
