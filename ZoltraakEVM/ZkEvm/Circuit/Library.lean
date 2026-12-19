import ZkEvm.Circuit.StorageOpcodes
import ZkEvm.Circuit.CopyOpcodes
import ZkEvm.Circuit.FrameExit
import ZkEvm.Circuit.AccountOpcodes
import ZkEvm.Circuit.FrameReturn
import ZkEvm.Circuit.LogOpcodes
import ZkEvm.Circuit.SelfDestruct
import ZkEvm.Circuit.CallOpcodes
import ZkEvm.Circuit.CallResolution
import ZkEvm.Circuit.CallEntry
import ZkEvm.Circuit.KeccakOpcode
import ZkEvm.Circuit.KeccakSlices
import ZkEvm.Circuit.CodeLoading
import ZkEvm.Circuit.CreationAddress
import ZkEvm.Circuit.CreationOpcodes
import ZkEvm.Circuit.IdentityPrecompile
import ZkEvm.Circuit.CreationPrecheck
import ZkEvm.Circuit.CreationCode
import ZkEvm.Circuit.CreationEntry
import ZkEvm.Circuit.CreationReturn
import ZkEvm.Circuit.Blake2Precompile
import ZkEvm.Circuit.NativeHashPrecompiles
import ZkEvm.Circuit.RootHashPrecompiles
import ZkEvm.Circuit.RootNative
import ZkEvm.Circuit.RootSettlement
import ZkEvm.Circuit.RootCreationReturn
import ZkEvm.Circuit.RootCodeCatalogue
import ZkEvm.Circuit.RootState
import ZkEvm.Circuit.RootCreationEntry
import ZkEvm.Circuit.RootPublic
import ZkEvm.Circuit.RootInputHistory
import ZkEvm.Circuit.DivisionOpcodes
import ZkEvm.Circuit.ModularOpcodes
import ZkEvm.Circuit.Exponentiation
import ZkEvm.Circuit.TrieCodec
import ZkEvm.Circuit.TrieReference
import ZkEvm.Circuit.TrieNodeHeader
import ZkEvm.Circuit.TrieAccount
import ZkEvm.Circuit.TrieNodes
import ZkEvm.Circuit.TrieLeaf
import ZkEvm.Circuit.TrieSharedOpen
import ZkEvm.Circuit.TrieSharedBranch
import ZkEvm.Circuit.TrieTraversal
import ZkEvm.Circuit.ModexpEngine
import ZkEvm.Circuit.EcrecoverPrecompile
import ZkEvm.Circuit.NativeReceipt

/-! Link the concrete finite component libraries without duplicating their
shared definitions. Named pure calls are resolved by the Rust compiler. -/
set_option autoImplicit false
namespace ZkEvm.Circuit

def concreteComponentLibrary : Except String (Array NamedCircuit) := do
  return (← integerComponents) ++ (← copyOpcodeWorkers) ++ (← storageOpcodeWorkers) ++
    (← frameExitWorkers) ++ (← accountOpcodeWorkers) ++ (← frameReturnWorkers) ++
    (← logOpcodeWorkers) ++ (← selfDestructWorkers) ++ (← callPrepareWorkers) ++ (← callResolutionWorkers) ++
    (← callEntryWorkers) ++
    (← keccakOpcodeWorkers) ++ (← keccakSliceWorkers) ++ (← codeLoadingWorkers) ++
    (← creationAddressWorkers) ++ (← creationPrepareWorkers) ++ (← identityPrecompileWorkers) ++
    (← creationPrecheckWorkers) ++ (← creationCodeWorkers) ++
    (← creationEntryWorkers) ++ (← creationReturnWorkers) ++ (← blake2PrecompileWorkers) ++
    (← nativeHashPrecompileWorkers) ++
    (← rootHashPrecompileWorkers) ++ (← rootNativeWorkers) ++ (← trieCodecWorkers) ++
    (← trieReferenceWorkers) ++ (← trieNodeHeaderWorkers) ++ (← trieAccountWorkers) ++
    (← trieInlineHeaderWorkers) ++ (← trieBranchWorkers) ++ (← triePathWorkers) ++
    (← trieLeafWorkers) ++ (← trieSharedOpenWorkers) ++ (← trieSharedBranchWorkers) ++
    (← trieSideOpenWorkers) ++ (← trieBranchPairWorkers) ++
    (← trieJumpWorkers) ++ (← trieFrontierWorkers) ++
    (← trieMixedBranchWorkers) ++ (← trieStorageValueWorkers) ++
    (← trieStorageDiscardWorkers) ++ (← trieLeafCompareWorkers) ++
    (← trieExtensionCompareWorkers) ++ (← rootSettlementWorkers) ++
    (← trieAccountValueWorkers) ++ (← rootCreationReturnWorkers) ++
    (← rootAdmissionWorkers) ++ (← rootCodeCatalogueWorkers) ++
    (← rootStateComponents) ++ (← rootCallResolutionWorkers) ++
    (← rootCallEffectsWorkers) ++ (← rootFrameWorkers) ++
    (← rootCreationEntryWorkers) ++ (← rootPublicWorkers) ++
    (← rootTransientWarmthWorkers) ++ (← rootInputHistoryWorkers) ++
    (← divisionOpcodeWorkers) ++
    (← modularOpcodeWorkers) ++ (← exponentiationWorkers) ++
    (← modexpAdmissionComponents) ++ (← wideProductComponents) ++
    (← wideRectProductComponents) ++ (← wideRemainderComponents) ++
    (← modexpEngineComponents) ++ (← ecrecoverPrecompileWorkers) ++
    (← nativeReceiptWorkers)

end ZkEvm.Circuit
