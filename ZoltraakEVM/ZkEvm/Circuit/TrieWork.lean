import ZkEvm.Circuit.TrieCodec
import ZkEvm.Circuit.NodeHash

/-! Message layouts for sparse paired trie work. Prefixes are right-aligned;
selected-key suffixes and virtual compact paths are left-aligned. Resource
workers consume these messages directly, without a generic read service. -/
set_option autoImplicit false
namespace ZkEvm.Circuit

/-- The common twenty-word context is run,role,owner3,generation,depth,
prefix4,keyCount,firstSuffix4,lastSuffix4. Each array argument has its
documented fixed width; constructors are used only with literal layouts. -/
def trieWorkContext (depth : PortWord) (prefixWords : Array PortWord)
    (count : PortWord) (firstSuffix lastSuffix : Array PortWord) : Array PortWord :=
  laneInputs 0 6 ++ #[depth] ++ prefixWords ++ #[count] ++ firstSuffix ++ lastSuffix

/-- An opened branch cursor contains no opaque claim or remaining path. -/
def trieWorkBranchCursor (viewId : PortWord) : Array PortWord :=
  #[constantWord 3,viewId,constantWord 0,constantWord 0] ++
    Array.replicate 4 (constantWord 0)

/-- An unopened child cursor carries the reference decoder's entire result.
The fourth word is the opening requirement, zero for an ordinary child. -/
def trieWorkReferenceCursor (kind size : PortWord)
    (payload : Array PortWord) : Array PortWord :=
  #[kind,constantWord 0,size,constantWord 0] ++ payload

def trieWorkMessage (context oldCursor newCursor : Array PortWord) : Array PortWord :=
  #[constantWord 81] ++ context ++ oldCursor ++ newCursor

end ZkEvm.Circuit
