# Canonical Word DSL

This is the schema-v2 language for the experimental word-valued computation layer. It describes a component's local arithmetic and its intended resource/call interfaces. It sits below opcode semantics and above the fixed chiplet protocols. The current executable proof path authenticates local chiplet computations; resource matching, call matching and complete EVM execution are still separate integration work. In particular, successfully proving a local ADD component does not yet prove an EVM execution.

The references below pin the [Lean schema](https://github.com/morgana-gpt/zoltraak/blob/78a56f3ae526d2b7e3b388b4068b800d42593091/ZoltraakEVM/ZkEvm/WordDsl.lean#L12-L114) and [Rust frontend](https://github.com/morgana-gpt/zoltraak/blob/78a56f3ae526d2b7e3b388b4068b800d42593091/src/dsl/word.rs#L36-L169) to the published DSL task commit. Backend references pin the separately published integration commit `3c16bd07ebfbe6aa67856529522fec0f07ce93a6`.

## Definitions

### Word

A **word** is a 64-bit value. For field operations it represents an element of F64 = GF(2⁶⁴), in the polynomial basis with modulus X⁶⁴ + X⁴ + X³ + X + 1. Field addition is XOR. A public coefficient whose bit j is set contains Xʲ; field multiplication is different from integer multiplication. Integer operations below state their own range and overflow rules. [Coefficient arithmetic](https://github.com/morgana-gpt/zoltraak/blob/78a56f3ae526d2b7e3b388b4068b800d42593091/ZoltraakEVM/ZkEvm/WordDsl.lean#L39-L60).

### Component and visit

A **component** is a reusable source declaration: a name, named inputs, instructions, assertions, named outputs, resource sends/receives, calls and return expressions. A **visit** is one invocation of that component with one vector of input words. The source does not contain a witness-selected list of instructions. [Source declaration](https://github.com/morgana-gpt/zoltraak/blob/78a56f3ae526d2b7e3b388b4068b800d42593091/ZoltraakEVM/ZkEvm/WordDsl.lean#L91-L114).

### Component frame and register

A **component frame** is the vector of words for one [visit](#component-and-visit): all declared inputs, followed by all instruction results in declaration order. A **register** is a unique name for one position in that vector. Each register has a human-readable role. The role documents intent; it supplies no trusted range assumption. Forward references and repeated register declarations are rejected. [Frame allocation](https://github.com/morgana-gpt/zoltraak/blob/78a56f3ae526d2b7e3b388b4068b800d42593091/src/dsl/word.rs#L558-L610).

The component frame is the primary committed data for that visit. The EVM input register named `frame` is instead a resource-owner identifier; it does not denote this vector or allocate an EVM call frame. [Primary packing and commitment](https://github.com/morgana-gpt/zoltraak/blob/3c16bd07ebfbe6aa67856529522fec0f07ce93a6/src/word_chiplets/protocol.rs#L285-L302).

### Expression

An **expression** is a word-affine function c XOR Σᵢ αᵢ·rᵢ, where c and αᵢ are public F64 elements and rᵢ are [registers](#component-frame-and-register). Serialized terms have distinct register names in increasing order and nonzero coefficients. An expression allocates no register. XOR and multiplication by a public field coefficient are expressions; general integer addition and arbitrary bit extraction are not. [Expression validation](https://github.com/morgana-gpt/zoltraak/blob/78a56f3ae526d2b7e3b388b4068b800d42593091/src/dsl/word.rs#L290-L307).

### Instruction

An **instruction** applies one supported operation to [expressions](#expression), declares its result registers and introduces the corresponding chiplet constraints. Every declared result occupies one component-frame word. There are no implicit carry-vector registers. Every operation below returns one word, except `addChain`, which returns one word per limb. [Instruction schema](https://github.com/morgana-gpt/zoltraak/blob/78a56f3ae526d2b7e3b388b4068b800d42593091/src/dsl/word.rs#L62-L119).

### Assertion

An **assertion** imposes a supported relation on [expressions](#expression) without declaring another result register. Assertions do not invoke an unrestricted host predicate. [Assertion schema](https://github.com/morgana-gpt/zoltraak/blob/78a56f3ae526d2b7e3b388b4068b800d42593091/src/dsl/word.rs#L120-L141).

### Chiplet invocation and port image

A **chiplet invocation** is one statically selected local relation check. Its family, public parameters and ordered ports are fixed by compilation. A **port image** is an [expression](#expression) evaluated on the [component frame](#component-frame-and-register) and assigned to one port of one chiplet invocation. A port image may be a register, a constant or an affine combination of registers. A chiplet invocation is distinct from the execution-call metadata described [below](#outputs-resource-ports-and-calls). [Invocation representation and construction](https://github.com/morgana-gpt/zoltraak/blob/78a56f3ae526d2b7e3b388b4068b800d42593091/src/dsl/word.rs#L869-L898).

| Quantity | Allocates primary committed words? | Example |
| --- | --- | --- |
| Input/result register | Yes, one word per declaration | `arithmetic_result_0` |
| Port image | No additional register | `stack_top_1 XOR stack_lower_1 XOR arithmetic_result_1` |
| Named output or resource argument | No additional register | An OR result expressed from its inputs and AND overlap |
| Internal chiplet circuit value | Not a DSL register | A CodeByte mux intermediate |

The public F64-affine matrix produces port images from committed component frames. A second public tiling gathers those images into dense batches by chiplet tag. Images may be materialized in prover memory, but they are authenticated as derived values rather than independently chosen primary registers. A register can feed many ports without being committed again. [Matrix representation](https://github.com/morgana-gpt/zoltraak/blob/3c16bd07ebfbe6aa67856529522fec0f07ce93a6/src/word_chiplets/matrix.rs#L17-L24), [public tiling](https://github.com/morgana-gpt/zoltraak/blob/3c16bd07ebfbe6aa67856529522fec0f07ce93a6/src/word_chiplets/dyadic.rs#L28-L50), [authentication back to primary words](https://github.com/morgana-gpt/zoltraak/blob/3c16bd07ebfbe6aa67856529522fec0f07ce93a6/src/word_chiplets/protocol.rs#L360-L389).

## Supported instructions and assertions

In the signatures below, a, b, v and each array entry are [expressions](#expression). Parameters k, w and direction are public source parameters; dynamic amount/index arguments are word expressions. Integers are unsigned. [Exact operation constructors](https://github.com/morgana-gpt/zoltraak/blob/78a56f3ae526d2b7e3b388b4068b800d42593091/ZoltraakEVM/ZkEvm/WordDsl.lean#L62-L77), [parameter validation and deterministic evaluation](https://github.com/morgana-gpt/zoltraak/blob/78a56f3ae526d2b7e3b388b4068b800d42593091/src/dsl/word.rs#L324-L395).

| Instruction signature | Result and admission condition |
| --- | --- |
| `fieldMul(a,b)` | F64 product a·b; no integer range restriction. |
| `and64(a,b)` | Bitwise a AND b over all 64 positions. |
| `add64(a,b,carryOut)` | Result (a+b) mod 2⁶⁴. `none` discards final carry; `some false` requires a+b < 2⁶⁴; `some true` requires a+b ≥ 2⁶⁴. |
| `sub64(a,b,borrowOut)` | Result (a−b) mod 2⁶⁴. `none` discards borrow; `some false` requires a ≥ b; `some true` requires a < b. Lowering uses a + bitwise-NOT(b) + 1, whose final carry is the complement of borrow. |
| `addChain(a[],b[],subtract)` | Equal lengths n, with 1 ≤ n ≤ 64; little-endian limbs. Result is A+B or A−B modulo 2^(64·n). Final overflow/borrow is discarded. No independent carry registers. |
| `narrowMul21(a,b)` | Exact integer a·b; requires a,b < 2²¹, so result < 2⁴². This is not F64 multiplication. |
| `slice(v,k,w)` | Low w bits of v >> k; requires 0 ≤ k ≤ 64 and 0 ≤ w ≤ 64−k. Width zero returns zero. Result range follows from the local constraint. |
| `fixedShift(v,k,direction)` | Fixed logical shift with zero fill; left truncates modulo 2⁶⁴. For k ≥ 64 the result is zero. |
| `shift64(v,amount,direction)` | Logical shift with zero fill; left truncates modulo 2⁶⁴. Requires amount < 64; an oversized amount is rejected. |
| `codeByte(code[4],index)` | Requires index < 32. Result is `(code[index/8] >> (8·(index mod 8))) AND 255`, with little-endian words; result < 256. |

Fixed slices/shifts lower to local AND constraints with field-scaled result images; they do not treat bit projection as F64-linear. Dynamic shifts and CodeByte use shared local Boolean GKR families. [Instruction lowering](https://github.com/morgana-gpt/zoltraak/blob/78a56f3ae526d2b7e3b388b4068b800d42593091/src/dsl/word.rs#L411-L554).

| Assertion signature | Required relation |
| --- | --- |
| `and64(a,b,product)` | product = a AND b. |
| `fieldMul(a,b,product)` | product = a·b in F64. |
| `range(v,w)` | 0 ≤ w ≤ 64 and v < 2ʷ; width zero forces zero, width 64 admits every word. |
| `equal(a,b)` | Equality of the two word values. |

Range and equality assertions lower through AND. Even the vacuous width-64 assertion validates its expression. Narrow ranges always come from constraints, not role strings. [Assertion lowering](https://github.com/morgana-gpt/zoltraak/blob/78a56f3ae526d2b7e3b388b4068b800d42593091/src/dsl/word.rs#L615-L659).

## Fixed backend: 17 batch tags, 7 families

These numbers identify chiplet batches, not EVM opcode components or component visits. Multiple source operations can use the same family: SUB uses addition, and fixed extraction uses AND. The current default binding is fixed; `images_with_backend` is an explicitly separate extension hook. [Default binding](https://github.com/morgana-gpt/zoltraak/blob/78a56f3ae526d2b7e3b388b4068b800d42593091/src/dsl/word.rs#L171-L203).

| Family | Batch tags | Ordered raw word ports | Relation |
| --- | --- | --- | --- |
| Field multiplication | 0 | a,b,product | F64 multiplication |
| Bitwise AND | 1 | a,b,product | 64 bitwise conjunctions |
| Addition | 2–10 | a,b,sum,nextCarryWord | One addition family, nine public boundary modes below |
| Narrow integer multiplication | 11 | a,b,product | Exact 21×21→42 bits |
| Prefix masks | 12,13 | amount,mask | amount < 64; low mask 2^amount−1, or retained-left mask 2^(64−amount)−1 |
| Variable shifts | 14,15 | amount,input,result | Left/right logical shift, amount < 64 |
| CodeByte | 16 | code0,code1,code2,code3,index,result | One byte selected from 32 bytes |

The registry contains all 17 tags. The source `Signature` enum currently exposes six families: prefix masks are available in the backend but have no canonical source operation yet. Keccak and BigMul are outside this particular seven-family registry. [Registry tags and modes](https://github.com/morgana-gpt/zoltraak/blob/3c16bd07ebfbe6aa67856529522fec0f07ce93a6/src/word_chiplets/protocol.rs#L18-L75), [registry arities](https://github.com/morgana-gpt/zoltraak/blob/3c16bd07ebfbe6aa67856529522fec0f07ce93a6/src/word_chiplets/protocol.rs#L201-L243), [mask convention](https://github.com/morgana-gpt/zoltraak/blob/3c16bd07ebfbe6aa67856529522fec0f07ce93a6/src/word_chiplets/mask64.rs#L16-L24), [mask amount bound](https://github.com/morgana-gpt/zoltraak/blob/3c16bd07ebfbe6aa67856529522fec0f07ce93a6/src/word_chiplets/mask64.rs#L174-L190).

### Current addition boundary modes

The public `initial_carry` is absent for an interior limb, zero for ordinary ADD's first limb, or one for SUB represented as a+NOT(b)+1. The public exit mode is `Continue`, `Modular` or `BindBoolean`. These three choices on each axis give the currently registered nine tags. They are fixed policies, not nine different integer operations or nine witness-selected execution paths.

| Initial carry policy | Continue | Modular | BindBoolean |
| --- | ---: | ---: | ---: |
| Not fixed by this invocation | 2 | 3 | 4 |
| Fixed zero | 5 | 6 | 7 |
| Fixed one | 8 | 9 | 10 |

For k = a XOR b XOR sum, the bits of k are incoming carries. A quadratic bitwise relation enforces consecutive carry propagation. `Continue` binds outgoing carry to bit zero of `nextCarryWord`; for a chain this image is a_next XOR b_next XOR sum_next. `Modular` ignores the final carry. `BindBoolean` requires the whole fourth port to be zero or one and binds it to outgoing carry. Thus the fourth port is not an independently committed carry vector. [Exact carry relation](https://github.com/morgana-gpt/zoltraak/blob/3c16bd07ebfbe6aa67856529522fec0f07ce93a6/src/word_chiplets/relations.rs#L8-L51), [chain port construction](https://github.com/morgana-gpt/zoltraak/blob/78a56f3ae526d2b7e3b388b4068b800d42593091/src/dsl/word.rs#L483-L513).

A four-mode structural interface is under discussion, including expressing SUB by the addition relation sum+b=a and moving Boolean carry-output ranges to separate assertions. That simplification is not implemented in the registry described here.

## Outputs, resource ports and calls

Named `outputs` are [expressions](#expression) returned to the host. `sends` and `receives` are nonempty tuples of expressions intended for resource/control matching. `calls` record a callee name, argument expressions and expected result expressions; `returns` describe the current component's callee-result interface. These declarations allocate no registers by themselves. [Source interfaces](https://github.com/morgana-gpt/zoltraak/blob/78a56f3ae526d2b7e3b388b4068b800d42593091/src/dsl/word.rs#L142-L169).

The current evaluator computes these interfaces as metadata. It does not execute a callee recursively. `compile_library` checks callee existence and argument/result arities. `Compiled::images()` emits only local chiplet invocations: it does not add permutation/resource matching, a call tree, or public-input/output binding for those metadata fields. Consequently the current WordProgram local proof does not establish those global properties. [Library checks](https://github.com/morgana-gpt/zoltraak/blob/78a56f3ae526d2b7e3b388b4068b800d42593091/src/dsl/word.rs#L725-L754), [metadata evaluation](https://github.com/morgana-gpt/zoltraak/blob/78a56f3ae526d2b7e3b388b4068b800d42593091/src/dsl/word.rs#L790-L821), [local image emission](https://github.com/morgana-gpt/zoltraak/blob/78a56f3ae526d2b7e3b388b4068b800d42593091/src/dsl/word.rs#L869-L898).

## Deterministic witness generation

Given input words, `evaluate` executes the fixed instruction list in order, appends result words, evaluates output/interface expressions, and checks native chiplet relations. Its `admitted` flag concerns those local relations only. `generate` returns an error when they fail. Diagnostic evaluation can still produce a rejected component frame; such a frame is not an admitted execution. The native checker is an oracle for development, not a cryptographic verifier. [Evaluator and generator](https://github.com/morgana-gpt/zoltraak/blob/78a56f3ae526d2b7e3b388b4068b800d42593091/src/dsl/word.rs#L775-L867).

The executable backend separately commits primary words, proves the registered chiplet relations, and authenticates their port claims through the public matrix and tilings. Arbitrary external storage/call behavior is not established by running the deterministic generator. [Backend proof stages](https://github.com/morgana-gpt/zoltraak/blob/3c16bd07ebfbe6aa67856529522fec0f07ce93a6/src/word_chiplets/protocol.rs#L285-L353).

## ADD/SUB construction walkthrough

The direct source uses the shared successful binary-stack constructor. Its 22 input registers have these roles. The shown widths are constrained packed fields or actual carrier widths, not narrower assumptions inferred from a name. [Input declarations](https://github.com/morgana-gpt/zoltraak/blob/78a56f3ae526d2b7e3b388b4068b800d42593091/ZoltraakEVM/ZkEvm/WordDsl/PackedArithmetic.lean#L60-L78).

| Named input | Meaning |
| --- | --- |
| `run` | Execution identifier; one 64-bit word |
| `frame` | Current EVM stack/RAM resource-owner identifier; one 64-bit word |
| `code` | Immutable code resource-owner identifier; one 64-bit word |
| `clock`, `pc`, `code_size` | Timestamp, byte program counter and code size; one 64-bit word each |
| `hot` | Remaining gas in bits 0–31, stack height in bits 32–42, paid memory extent in bits 43–63 |
| `code_word_0` … `code_word_3` | The current 32-byte code block; four 64-bit words |
| `stack_top_0` … `stack_top_3` | Top 256-bit stack value, in little-endian limbs |
| `stack_lower_0` … `stack_lower_3` | Second 256-bit stack value, in little-endian limbs |
| `top_time`, `lower_time`, `code_time` | Previous timestamps of the corresponding resource cells; one 64-bit word each |

First, `addChain` declares four `arithmetic_result` limbs. ADD computes top+lower modulo 2²⁵⁶; SUB computes top−lower modulo 2²⁵⁶. For ADD's first limb the ports are `[stack_top_0, stack_lower_0, arithmetic_result_0, stack_top_1 XOR stack_lower_1 XOR arithmetic_result_1]`. That is four port images but only one newly declared result register. SUB complements each right-input image and starts with carry one. [Arithmetic declarations](https://github.com/morgana-gpt/zoltraak/blob/78a56f3ae526d2b7e3b388b4068b800d42593091/ZoltraakEVM/ZkEvm/WordDsl/PackedArithmetic.lean#L40-L44).

The common instructions then declare ten more result registers. [Bookkeeping and assertions](https://github.com/morgana-gpt/zoltraak/blob/78a56f3ae526d2b7e3b388b4068b800d42593091/ZoltraakEVM/ZkEvm/WordDsl/PackedArithmetic.lean#L79-L104).

| Result register | Construction and purpose |
| --- | --- |
| `clock_next`, `pc_next` | Checked increments by one; 64-bit overflow is forbidden |
| `hot_next` | Subtract 3 + 2³², charging three gas and removing one stack entry |
| `height_one` | Extract successor height from `hot_next`; also the old top-cell index |
| `height_two` | Checked `height_one−1`; index where the binary result is stored |
| `pc_low` | Extract the low five PC bits |
| `fetched` | CodeByte at index 31 XOR `pc_low`, using the existing code-block byte convention |
| `top_difference`, `lower_difference`, `code_difference` | Wrapping previous_time−clock, with borrow required; each previous timestamp must be strictly earlier |

Assertions inspect the packed subtraction's carry bits at positions 32 and 43, preventing borrowing between gas, height and memory fields. The checked height subtraction and successor-height range require an original height from 2 through 1024. The code-block index is the expression X⁻⁵·(pc XOR pc_low), equal to pc >> 5 because the low five bits have been removed. It is a port expression, not another result register.

The component receives the old control tuple, two stack cells and a code cell. It sends the successor control tuple, the top stack cell at its updated timestamp, the arithmetic result in the second stack cell, and the unchanged code cell at its updated timestamp. These are intended resource semantics; their global matching remains the [metadata integration boundary](#outputs-resource-ports-and-calls). `code_size` is carried through; this local body alone does not prove code-boundary validity. [Tuple layouts](https://github.com/morgana-gpt/zoltraak/blob/78a56f3ae526d2b7e3b388b4068b800d42593091/ZoltraakEVM/ZkEvm/WordDsl/PackedArithmetic.lean#L20-L24), [resource and output expressions](https://github.com/morgana-gpt/zoltraak/blob/78a56f3ae526d2b7e3b388b4068b800d42593091/ZoltraakEVM/ZkEvm/WordDsl/PackedArithmetic.lean#L105-L120).

Each ADD/SUB visit therefore has 36 primary words: 22 inputs plus 14 results. Its eleven addition invocations have 44 port images; four AND invocations have 12; CodeByte has six. The total is 62 port images, not 62 extra committed registers. AND/OR use the same constructor with four conjunction results instead; XOR uses affine outputs and needs no arithmetic-result registers. [Shared binary operations](https://github.com/morgana-gpt/zoltraak/blob/78a56f3ae526d2b7e3b388b4068b800d42593091/ZoltraakEVM/ZkEvm/WordDsl/PackedArithmetic.lean#L26-L58).
