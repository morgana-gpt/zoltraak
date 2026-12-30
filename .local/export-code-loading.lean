import ZkEvm.WordDsl.CodeLoading
import ZkEvm.WordDsl.CodeFinalization
import ZkEvm.WordDsl.Jump

def main (arguments : List String) : IO Unit := do
  match arguments with
  | [path] => IO.FS.writeFile path ((Lean.toJson (
      ZkEvm.WordDsl.CodeLoading.components ++ ZkEvm.WordDsl.CodeFinalization.components ++
      #[ZkEvm.WordDsl.Jump.jump])).compress ++ "\n")
  | _ => throw (IO.userError "expected an output path")
