import ZkEvm.WordDsl.IndexedEnvironment
import ZkEvm.WordDsl.SourceFault
import ZkEvm.WordDsl.Calldata
import ZkEvm.WordDsl.CompletedControlFault

private def unwrap (result : Except String (Array ZkEvm.WordDsl.Source)) : IO (Array ZkEvm.WordDsl.Source) :=
  match result with
  | .ok values => pure values
  | .error message => throw (IO.userError message)

def main (arguments : List String) : IO Unit := do
  let directory ← match arguments with
    | [directory] => pure directory
    | _ => throw (IO.userError "expected an output directory")
  let fault ← unwrap ZkEvm.WordDsl.SourceFault.components
  let completed ← unwrap ZkEvm.WordDsl.CompletedControlFault.components
  for (suffix, sources) in [
      ("indexed-environment",ZkEvm.WordDsl.IndexedEnvironment.components),
      ("source-faults",fault),
      ("calldata",ZkEvm.WordDsl.Calldata.components),
      ("completed-control-fault",completed)] do
    IO.FS.writeFile s!"{directory}/word-dsl-v2-{suffix}.json" ((Lean.toJson sources).compress ++ "\n")
