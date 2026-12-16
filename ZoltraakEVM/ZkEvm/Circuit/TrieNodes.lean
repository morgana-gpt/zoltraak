import ZkEvm.Circuit.TrieInlineHeader
import ZkEvm.Circuit.TrieBranch
import ZkEvm.Circuit.TriePath

/-! Focused executable node-parser library. The complete EVM library already
contains the two shared pure codecs, so it appends only the new workers. -/
set_option autoImplicit false
namespace ZkEvm.Circuit

def trieNodeParserComponents : Except String (Array NamedCircuit) := do
  return (← nodeHashWorkers) ++ (← trieNodeHeaderWorkers) ++
    (← trieInlineHeaderWorkers) ++ (← trieBranchWorkers) ++ (← triePathWorkers) ++
    #[← trieCompactPathDecode,← trieChildReferenceDecode]

end ZkEvm.Circuit
