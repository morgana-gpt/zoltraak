import ZkEvm.Circuit.TrieNodes
import ZkEvm.Circuit.TrieLeaf
import ZkEvm.Circuit.TrieSharedOpen
import ZkEvm.Circuit.TrieSharedBranch
import ZkEvm.Circuit.TrieSideOpen
import ZkEvm.Circuit.TrieBranchPair
import ZkEvm.Circuit.TrieJump
import ZkEvm.Circuit.TrieFrontier

/-! Focused executable trie stages and their shared pure codecs. This is
a linkable component collection, not a completed root authenticator. -/
set_option autoImplicit false
namespace ZkEvm.Circuit

def trieTraversalStageComponents : Except String (Array NamedCircuit) := do
  return (← trieNodeParserComponents) ++ (← trieLeafWorkers) ++
    (← trieSharedOpenWorkers) ++ (← trieSharedBranchWorkers) ++
    (← trieSideOpenWorkers) ++ (← trieBranchPairWorkers) ++
    (← trieJumpWorkers) ++ (← trieFrontierWorkers) ++
    #[← trieUIntDecode true,← trieAccountDecode]

end ZkEvm.Circuit
