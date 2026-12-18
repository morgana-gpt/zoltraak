import ZkEvm.WordDsl.CopyResources

def main (arguments : List String) : IO Unit := do
  match arguments with
  | [path] => IO.FS.writeFile path ((Lean.toJson
      (ZkEvm.WordDsl.CopyResources.components.filter fun source =>
        source.name == "copy_resource_slice_done" || source.name == "copy_resource_resume")).compress ++ "\n")
  | _ => throw (IO.userError "expected an output path")
