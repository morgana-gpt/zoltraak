import ZkEvm.Circuit.TrieNodes
import ZkEvm.Circuit.TrieLeaf
import ZkEvm.Circuit.TrieSharedOpen
import ZkEvm.Circuit.TrieSharedBranch
import ZkEvm.Circuit.TrieSideOpen
import ZkEvm.Circuit.TrieBranchPair
import ZkEvm.Circuit.TrieJump
import ZkEvm.Circuit.TrieFrontier
import ZkEvm.Circuit.TrieMixedBranch
import ZkEvm.Circuit.TrieStorageValue
import ZkEvm.Circuit.TrieStorageDiscard
import ZkEvm.Circuit.TrieLeafCompare
import ZkEvm.Circuit.TrieExtensionCompare
import ZkEvm.Circuit.TrieAccountValue

/-! Focused executable trie stages and their shared pure codecs. This is
a linkable component collection, not a completed root authenticator. -/
set_option autoImplicit false
namespace ZkEvm.Circuit

def trieTraversalStageComponents : Except String (Array NamedCircuit) := do
  return (← trieNodeParserComponents) ++ (← trieLeafWorkers) ++
    (← trieSharedOpenWorkers) ++ (← trieSharedBranchWorkers) ++
    (← trieSideOpenWorkers) ++ (← trieBranchPairWorkers) ++
    (← trieJumpWorkers) ++ (← trieFrontierWorkers) ++
    (← trieMixedBranchWorkers) ++ (← trieStorageValueWorkers) ++
    (← trieStorageDiscardWorkers) ++ (← trieLeafCompareWorkers) ++
    (← trieExtensionCompareWorkers) ++ (← trieAccountValueWorkers) ++
    #[← trieUIntDecode true,← trieAccountDecode]

end ZkEvm.Circuit
