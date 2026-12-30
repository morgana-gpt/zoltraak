from pathlib import Path
import re
root=Path('ZoltraakEVM/ZkEvm/Circuit')
sha='7aee7990a12784d30259488a092dd5bbf30c40e8'
definitions={}
for p in root.glob('*.lean'):
 for i,line in enumerate(p.read_text().splitlines(),1):
  m=re.match(r'def (\w+)',line)
  if m:definitions[m[1]]=(str(p),i)
def link(name):
 path,line=definitions[name]
 return f'[{name}](https://github.com/morgana-gpt/zoltraak/blob/{sha}/{path}#L{line})'
groups=[
('Common arithmetic / stack / control prefix',['integerComponents'],'In progress','DSL + algebra','Only ADD/SUB/AND/OR/XOR are rewritten. Remaining unary/index/shift/comparison and MUL bodies need the shared StackStep template, scalar zero/comparison operations and explicit product receipts.'),
('Copy opcode clients',['copyOpcodeWorkers'],'Blocked','Queued source pass','Direct rewrite plus slice/window helpers, memory pricing calls and authenticated copy-job/continuation messages.'),
('Storage opcode clients',['storageOpcodeWorkers'],'Blocked','Queued source pass','Direct rewrite plus typed KV/journal/warmth buses and exact pricing/call receipts; no independent KV read/write component.'),
('Frame exits and parent return',['frameExitWorkers','frameReturnWorkers'],'Blocked','Queued source pass','Direct rewrite plus stable return slices, rollback/copy continuations and frame-halt resource matching.'),
('Account access and EXTCODECOPY',['accountOpcodeWorkers'],'Blocked','Queued source pass','Direct rewrite plus account/code/warmth namespaces, undo history and shared copy-job adapter.'),
('LOG0–LOG4',['logOpcodeWorkers'],'Blocked','Queued source pass','Direct rewrite plus log metadata/journal declarations and copy snapshots; retain pooled topic-count bodies.'),
('SELFDESTRUCT',['selfDestructWorkers'],'Blocked','Queued source pass','Direct rewrite plus coalesced account visits, lifecycle markers and journal matching; preserve rare touch/wrap cases.'),
('CALL preparation',['callPrepareWorkers'],'Blocked','Queued source pass','Direct rewrite plus immediate memory pricing, result reservation and explicit argument/continuation messages.'),
('CALL target resolution',['callResolutionWorkers'],'Blocked','Queued source pass','Direct rewrite plus account/code/delegation/native target receipts and access charging.'),
('CALL child entry',['callEntryWorkers'],'Blocked','Queued source pass','Direct rewrite plus depth/balance comparisons, explicit cold-context initialization and commit/rollback marks.'),
('KECCAK256 and byte-slice hashing',['keccakOpcodeWorkers','keccakSliceWorkers'],'Blocked','Queued source pass','Direct word loading/padding and job rewrite; actual Keccak-f stays distinguished and needs a typed accelerator receipt adapter.'),
('Code loading and jumpdest precomputation',['codeLoadingWorkers'],'In progress','DSL source mission','Direct scan/catalogue rewrite, byte-membership/scalar helpers, immutable code declarations and Keccak/copy job adapters. Preserve one precomputed bitmap, not a runtime jump scan.'),
('CREATE/CREATE2 address and preparation',['creationAddressWorkers','creationPrepareWorkers','creationPrecheckWorkers'],'Blocked','Queued source pass','Direct rewrite plus exact nonce/balance/depth checks, immediate gas/memory charging and distinguished Keccak receipt.'),
('Creation snapshots, entry and return',['creationCodeWorkers','creationEntryWorkers','creationReturnWorkers'],'Blocked','Queued source pass','Direct rewrite plus code catalogue/copy job, child context/lifetime, rollback and code-deposit adapters.'),
('Identity precompile',['identityPrecompileWorkers'],'Blocked','Queued source pass','Direct control/price rewrite plus the shared copy/output-slice adapter.'),
('Hash precompile drivers',['blake2PrecompileWorkers','nativeHashPrecompileWorkers'],'Blocked','Queued source pass','Direct driver/word compression rewrite or explicitly retained accelerator interface; no opaque native-only predicate. Needs byte loaders, native pricing and actual compression receipts.'),
('Root native/hash precompile adapters',['rootHashPrecompileWorkers','rootNativeWorkers'],'Blocked','Queued source pass','Direct root adapter rewrite plus authenticated native input/output and frame-halt messages.'),
('Trie codecs and bounded node headers',['trieCodecWorkers','trieReferenceWorkers','trieNodeHeaderWorkers','trieInlineHeaderWorkers'],'Blocked','Queued source pass','Direct byte/range/parser rewrite with scalar zero/comparison helpers and bounded node-cache histories.'),
('Trie account values',['trieAccountWorkers','trieAccountValueWorkers'],'Blocked','Queued source pass','Direct RLP/account value rewrite plus authenticated field/lifecycle histories and code-manifest adapter.'),
('Trie branch families',['trieBranchWorkers','trieSharedBranchWorkers','trieSideOpenWorkers','trieBranchPairWorkers','trieMixedBranchWorkers'],'Blocked','Queued source pass','Direct shared/distinct/mixed branch rewrite plus node-opening and recursive work buses. Retain multiopen sharing.'),
('Trie path and leaf comparison',['triePathWorkers','trieLeafWorkers','trieLeafCompareWorkers','trieExtensionCompareWorkers'],'Blocked','Queued source pass','Direct nibble/path/leaf rewrite with scalar comparisons and authenticated bounded byte views.'),
('Trie shared opening, jumps and frontier',['trieSharedOpenWorkers','trieJumpWorkers','trieFrontierWorkers'],'Blocked','Queued source pass','Direct traversal rewrite plus actual Keccak openings, ranked work messages and unchanged-frontier receipts.'),
('Trie storage terminals',['trieStorageValueWorkers','trieStorageDiscardWorkers'],'Blocked','Queued source pass','Direct terminal rewrite plus storage-key/value linkage and commit/discard resource matching.'),
('Root settlement',['rootSettlementWorkers'],'Blocked','Queued source pass','Direct settlement/refund/deletion rewrite plus final KV/log/code/output boundary adapters.'),
('Root creation return/entry',['rootCreationReturnWorkers','rootCreationEntryWorkers'],'Blocked','Queued source pass','Direct constructor/root continuation rewrite plus code deposit, output slices and rollback matching.'),
('Root admission and catalogue',['rootAdmissionWorkers','rootCodeCatalogueWorkers'],'Blocked','Queued source pass','Direct admission/catalogue rewrite with gas < 2^32 and actual initial-state/code/public boundary adapters.'),
('Root state',['rootStateComponents'],'Blocked','Queued source pass','Direct root-binding rewrite plus account/storage traversal and initial/final authenticated-state receipts.'),
('Root call resolution/effects/frame',['rootCallResolutionWorkers','rootCallEffectsWorkers','rootFrameWorkers'],'Blocked','Queued source pass','Direct root launch/effects rewrite plus explicit field histories, child context, transfer undo and call matching.'),
('Root public output',['rootPublicWorkers'],'Blocked','Queued source pass','Direct output/log/root assembly rewrite plus binding to the actual public statement.'),
('Root warmth and input history',['rootTransientWarmthWorkers','rootInputHistoryWorkers'],'Blocked','Queued source pass','Direct declaration/closure rewrite plus transaction lifetime, transient reset and input history boundaries.'),
('Division and modular opcodes',['divisionOpcodeWorkers','modularOpcodeWorkers'],'Blocked','Algebra mission','Direct pooled width/sign/zero-divisor rewrite; needs canonical comparisons plus actual integer product/quotient/remainder receipt adapter.'),
('Exponentiation',['exponentiationWorkers'],'Blocked','Algebra mission','Direct loop/job rewrite with explicit bounded integer-product calls, resource rank and continuation adapter.'),
('Wide product, remainder and MODEXP',['modexpAdmissionComponents','wideProductComponents','wideRectProductComponents','wideRemainderComponents','modexpEngineComponents'],'Blocked','Algebra mission','Direct coordinator rewrite and explicit BigMul/product receipts; preserve narrow actual widths and do not replace integer multiplication by F64 multiplication.'),
]
expected=set(re.findall(r'← (\w+)',(root/'Library.lean').read_text().split('def concreteComponentLibrary',1)[1]))
covered={name for _,names,*_ in groups for name in names}
assert expected==covered,(expected-covered,covered-expected)
text='''## Complete migration inventory

The migration is not finished. The current direct export contains five successful binary opcode bodies (ADD, SUB, AND, OR, XOR) and one general-memory-growth helper. Their local word-protocol checks do not establish resource/call matching or complete EVM execution. The maintained legacy CSV has 897 physical rows: 828 review rows and 69 explicitly unused standalone helpers. These are not a denominator for a six-body coverage percentage: shared families and retired helpers make source bodies and old physical IDs different quantities.

The table covers every one of the 65 aggregate entries in the [legacy linker](https://github.com/morgana-gpt/zoltraak/blob/7aee7990a12784d30259488a092dd5bbf30c40e8/ZoltraakEVM/ZkEvm/Circuit/Library.lean#L51-L80), plus its common transitive prefix below. **Done** means direct source and local checks exist. **In progress** names the active source mission. **Blocked** identifies an explicit missing primitive/adapter and an unwritten direct source; it does not prohibit authoring the local interface before its bus backend is connected. All resource/call/global-boundary rows still require matching integration.

| Family / legacy aggregate | Status | Source owner / pass | Missing work or adapter |
| --- | --- | --- | --- |
| ADD/SUB/AND/OR/XOR optimistic bodies | Done | Direct PackedArithmetic source | Resource/control matching remains external. ADD/SUB retain 36 named source words in 37 physical words. |
| General memory growth | Done | Direct Memory.grow source | Actual pure-call receipt wiring remains external. Complete cost bits and immediate gas subtraction are retained. |
| Empty/within/one-word/exceptional memory helpers | In progress | Arithmetic source pass | Direct helper rewrites and scalar comparison/zero-test results; preserve empty-range arbitrary offsets and full exceptional quotes. |
| POP, JUMPDEST, hot getters, DUP/SWAP, sequential fetch | In progress | DSL source mission | Public StackStep template, explicit checked byte/depth parameters and local history ports. No separate Fetch/read/write component. |
| PUSH1–PUSH32 and JUMP/JUMPI | In progress | DSL source mission | Shared variable word-window/select helpers, scalar zero/comparison results and existing padded code / precomputed jumpdest histories. |
| Shared source-fault / next-fault / STOP / fault bodies | In progress | DSL source mission | Canonical flags, opcode membership, conditional history updates and shared halt matching. No components for each undefined byte. |
| Copy engine, scratch declarations, undo journal | Blocked | Queued source pass | Direct alignment/tail/overlap loops, declaration/endpoints and rollback protocol rewrite; typed history/job buses are not connected yet. |
| RLP and node-hash transitive prefix | Blocked | Queued source pass | Direct bounded byte parser/loader rewrite, scalar helpers, node-cache history and actual distinguished Keccak receipts. |
'''
for family,names,status,owner,missing in groups:
 text+='| '+family+' — '+', '.join(link(n) for n in names)+' | '+status+' | '+owner+' | '+missing+' |\n'
text+='''
The 69 `unused_pure_helper` rows are retired review material, not a request to reproduce unused Boolean wrappers in the word DSL. Referenced helpers still need direct implementations or explicit accelerator/call receipts. Old pure calls, private job messages and EVM resource accesses remain distinct interfaces; no adapter may infer arguments from the entire physical frame.

### Shared StackStep source API

The shared module will expose `Word256` with four little-endian expression fields (`limb0` through `limb3`) and `toArray` / `ofPrefix` helpers. `Body` contains `extraInputs`, `instructions`, `assertions`, `result : Word256`, and explicit `calls`. `binary(name, opcode, gasCost, body)` and `unary` build a complete source without editing a central opcode factory. Opcode and gas cost are expressions, so a checked shared family or dynamic narrow charge is possible without changing dispatch policy.

Body instructions see the named control/code/stack inputs and their own earlier results. Binary inputs retain `stack_top_0`…`stack_top_3` and `stack_lower_0`…`stack_lower_3`; unary uses the top word. Template bookkeeping is appended after the body. It owns packed hot charging, stack bounds, clock/PC/fetch, timestamp checks and inline history metadata. Body calls declare exact argument/result expressions; compiler-generated internal words never enter that interface. The template implementation is the next source commit; the API is recorded here before authoring dependent families.

'''
p=Path('IRs/Experimental-word-DSL-migration.md');s=p.read_text();marker='## Definitions\n';assertmarker=s.count(marker);assert assertmarker==1
s=s.replace(marker,text+marker);p.write_text(s)
print('Covered linker aggregate families:',len(covered))
