import ZkEvm.Circuit.Library
open ZkEvm.Circuit

def main (args : List String) : IO Unit := do
  let (path, selection) ← match args with
    | [path] => pure (path,concreteComponentLibrary)
    | [path,"copy-slices"] => pure (path,copySliceWorkers)
    | [path,"selfdestruct"] => pure (path,selfDestructWorkers)
    | [path,"logs"] => pure (path,logOpcodeWorkers)
    | [path,"call-entry"] => pure (path,callEntryWorkers)
    | [path,"call-cold"] => pure (path,scratchDeclarationWorkers)
    | [path,"scratch-declarations"] => pure (path,scratchDeclarationWorkers)
    | [path,"call-prepare"] => pure (path,callPrepareWorkers)
    | [path,"call-resolution"] => pure (path,callResolutionWorkers)
    | [path,"keccak-slices"] => pure (path,keccakSliceWorkers)
    | [path,"code-loading"] => pure (path,codeLoadingWorkers)
    | [path,"identity"] => pure (path,identityPrecompileWorkers)
    | [path,"creation-address"] => pure (path,creationAddressWorkers)
    | [path,"creation-code"] => pure (path,creationCodeWorkers)
    | [path,"creation-precheck"] => pure (path,creationPrecheckWorkers)
    | [path,"creation-entry"] => pure (path,creationEntryWorkers)
    | [path,"creation-return"] => pure (path,creationReturnWorkers)
    | [path,"blake2"] => pure (path,blake2PrecompileWorkers)
    | [path,"hash-precompiles"] => pure (path,nativeHashPrecompileWorkers)
    | [path,"root-hash"] => pure (path,rootHashPrecompileWorkers)
    | [path,"root-native"] => pure (path,rootNativeWorkers)
    | [path,"root-settlement"] => pure (path,rootSettlementWorkers)
    | [path,"root-creation-return"] => pure (path,rootCreationReturnWorkers)
    | [path,"root-admission"] => pure (path,do
        return (← rootAdmissionWorkers) ++ (← rootCodeCatalogueWorkers))
    | [path,"root-state"] => pure (path,rootStateComponents)
    | [path,"root-message-entry"] => pure (path,do
        return (← rootCallResolutionWorkers) ++ (← rootCallEffectsWorkers) ++
          (← rootFrameWorkers) ++ (← rootCreationEntryWorkers))
    | [path,"root-public"] => pure (path,rootPublicWorkers)
    | [path,"root-auxiliary"] => pure (path,do
        return (← rootTransientWarmthWorkers) ++ (← rootInputHistoryWorkers))
    | [path,"division"] => pure (path,divisionOpcodeWorkers)
    | [path,"modular"] => pure (path,modularOpcodeWorkers)
    | [path,"exponentiation"] => pure (path,exponentiationWorkers)
    | [path,"modexp"] => pure (path,do
        return (← modexpAdmissionComponents) ++ (← wideProductComponents) ++
          (← wideRectProductComponents) ++ (← wideRemainderComponents) ++
          (← modexpEngineComponents))
    | [path,"trie-codecs"] => pure (path,trieCodecWorkers)
    | [path,"trie-reference"] => pure (path,trieReferenceWorkers)
    | [path,"trie-node-header"] => pure (path,trieNodeHeaderWorkers)
    | [path,"trie-account"] => pure (path,trieAccountWorkers)
    | [path,"trie-nodes"] => pure (path,trieNodeParserComponents)
    | [path,"trie-leaves"] => pure (path,trieLeafWorkers)
    | [path,"trie-work"] => pure (path,trieTraversalStageComponents)
    | [path,"trie-side-open"] => pure (path,trieSideOpenWorkers)
    | [path,"trie-branch-pair"] => pure (path,trieBranchPairWorkers)
    | [path,"trie-jumps"] => pure (path,trieJumpWorkers)
    | [path,"trie-frontiers"] => pure (path,trieFrontierWorkers)
    | [path,"trie-mixed-branch"] => pure (path,trieMixedBranchWorkers)
    | [path,"trie-storage-value"] => pure (path,trieStorageValueWorkers)
    | [path,"trie-storage-discard"] => pure (path,trieStorageDiscardWorkers)
    | [path,"trie-leaf-compare"] => pure (path,trieLeafCompareWorkers)
    | [path,"trie-extension-compare"] => pure (path,trieExtensionCompareWorkers)
    | [path,"trie-account-value"] => pure (path,trieAccountValueWorkers)
    | [path,"node-hash"] => pure (path,nodeHashWorkers)
    | [path,"creation-prepare"] => pure (path, do
        return #[← memoryGrow,← memoryQuote] ++ (← creationPrepareWorkers))
    | [path,"keccak"] => pure (path, do
        return #[← memoryGrow,← memoryQuote] ++ (← keccakOpcodeWorkers) ++ (← keccakSliceWorkers))
    | [path,"frame-return"] => pure (path,frameReturnWorkers)
    | [path,"accounts"] => pure (path,accountOpcodeWorkers)
    | [path,"frame-exits"] => pure (path,frameExitWorkers)
    | [path,"storage"] => pure (path,storageOpcodeWorkers)
    | [path,"copy-opcodes"] => pure (path,copyOpcodeWorkers)
    | [path,"copy"] => pure (path, do
        return (← copyResourceComponents) ++ (← copySliceWorkers))
    | _ => throw (IO.userError "expected output path, optionally followed by copy, copy-slices, copy-opcodes, frame-exits, frame-return, accounts, storage, logs, selfdestruct, call-prepare, call-resolution, call-entry, call-cold, scratch-declarations, keccak, keccak-slices, code-loading, identity, creation-address, creation-prepare, creation-precheck, creation-code, creation-entry, creation-return, blake2, hash-precompiles, root-hash, root-native, root-settlement, root-creation-return, root-admission, root-state, root-message-entry, root-public, root-auxiliary, division, modular, exponentiation, modexp, trie-codecs, trie-reference, trie-node-header, trie-account, trie-nodes, trie-leaves, trie-work, trie-side-open, trie-branch-pair, trie-jumps, trie-frontiers, trie-mixed-branch, trie-storage-value, trie-storage-discard, trie-leaf-compare, trie-extension-compare, trie-account-value or node-hash")
  let circuits ← match selection with
    | .ok circuits => pure circuits
    | .error reason => throw (IO.userError reason)
  IO.FS.writeFile path ((Lean.toJson circuits).compress ++ "\n")
