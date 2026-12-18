import ZkEvm.WordDsl.Type2Header
import ZkEvm.WordDsl.ImmutableInputDeclarations
open ZkEvm.WordDsl

def main : IO Unit := do
  let sources := RlpHeader.components ++ Type2Header.components ++
    (match ImmutableInputDeclarations.components with | .ok value => value | .error error => panic! error)
  IO.println (Lean.toJson sources).compress
