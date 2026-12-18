# Canonical Word DSL

This is the schema-v2 language for the experimental word-valued computation layer. It describes a component's local arithmetic and its intended resource/call interfaces. It sits below opcode semantics and above the fixed chiplet protocols. The local executable proof path authenticates chiplet computations. An explicit [linker](Word-DSL-linking.md) now also matches declared resource tuples and callable receipts through the same commitment; complete EVM resource protocols and execution remain integration work. In particular, successfully proving a local ADD component does not yet prove an EVM execution.

The references below pin the [Lean schema](https://github.com/morgana-gpt/zoltraak/blob/ae3322c96fa1881bb77a3b4fd0c587a776113659/ZoltraakEVM/ZkEvm/WordDsl.lean#L14-L130) and [Rust frontend](https://github.com/morgana-gpt/zoltraak/blob/ae3322c96fa1881bb77a3b4fd0c587a776113659/src/dsl/word.rs#L40-L195) to the published DSL task commit. The uniform addition and mask-based shift paths now run through complete shared-word proofs. Subsequent scalar operations and implementation-word roles are recorded below. Transport references pin the earlier published backend commit `3c16bd07ebfbe6aa67856529522fec0f07ce93a6`; they do not assert that its old registry already implements the selected replacement.

## Definitions

### Word

A **word** is a 64-bit value. For field operations it represents an element of F64 = GF(2⁶⁴), in the polynomial basis with modulus X⁶⁴ + X⁴ + X³ + X + 1. Field addition is XOR. A public coefficient whose bit j is set contains Xʲ; field multiplication is different from integer multiplication. Integer operations below state their own range and overflow rules. [Coefficient arithmetic](https://github.com/morgana-gpt/zoltraak/blob/ae3322c96fa1881bb77a3b4fd0c587a776113659/ZoltraakEVM/ZkEvm/WordDsl.lean#L41-L62).

### Component and visit

A **component** is a reusable source declaration: a name, named inputs, instructions, assertions, named outputs, resource sends/receives, calls and return expressions. A **visit** is one invocation of that component with one vector of input words. The source does not contain a witness-selected list of instructions. [Source declaration](https://github.com/morgana-gpt/zoltraak/blob/ae3322c96fa1881bb77a3b4fd0c587a776113659/ZoltraakEVM/ZkEvm/WordDsl.lean#L107-L130).

### Component frame and register

A **component frame** is the physical word vector for one [visit](#component-and-visit): all declared inputs, followed by each instruction's results and any compiler-owned implementation words. A **register** is a unique source name for a declared input/result position in that vector. Compiler-owned words have no source name. They hold discarded carries, zero-test inverses, comparison differences or Keccak midpoint lanes, with an explicit auxiliary-kind marker. Each register has a human-readable role. The role documents intent; it supplies no trusted range assumption. Forward references and repeated register declarations are rejected. [Frame allocation](https://github.com/morgana-gpt/zoltraak/blob/ae3322c96fa1881bb77a3b4fd0c587a776113659/src/dsl/word.rs#L683-L746).

The component frame is the primary committed data for that visit. The EVM input register named `frame` is instead a resource-owner identifier; it does not denote this vector or allocate an EVM call frame. [Primary packing and commitment](https://github.com/morgana-gpt/zoltraak/blob/3c16bd07ebfbe6aa67856529522fec0f07ce93a6/src/word_chiplets/protocol.rs#L285-L302).

### Source trace

The **source trace** is the component frame projected to named input/result columns in declaration order. A compiler-owned **internal carry** is an unnamed implementation word for discarded modular carry. It appears in the physical frame but never in the source trace, source expressions, outputs or resource/call arguments. `Compiled::source_trace(frame)` checks physical frame length before projecting. The generator emits a canonical zero/one carry; verification constrains only its low bit and permits arbitrary unused upper bits. It is not a semantic Boolean result, so no unnecessary whole-word range assertion is added. [Internal allocation](https://github.com/morgana-gpt/zoltraak/blob/ae3322c96fa1881bb77a3b4fd0c587a776113659/src/dsl/word.rs#L716-L743), [source projection](https://github.com/morgana-gpt/zoltraak/blob/ae3322c96fa1881bb77a3b4fd0c587a776113659/src/dsl/word.rs#L906-L917).

### Expression

An **expression** is a word-affine function c XOR Σᵢ αᵢ·rᵢ, where c and αᵢ are public F64 elements and rᵢ are [registers](#component-frame-and-register). Serialized terms have distinct register names in increasing order and nonzero coefficients. An expression allocates no register. XOR and multiplication by a public field coefficient are expressions; general integer addition and arbitrary bit extraction are not. [Expression validation](https://github.com/morgana-gpt/zoltraak/blob/ae3322c96fa1881bb77a3b4fd0c587a776113659/src/dsl/word.rs#L342-L360).

### Instruction

An **instruction** applies one supported operation to [expressions](#expression), declares its result registers and introduces the corresponding chiplet constraints. Every declared result occupies one component-frame word. There are no implicit carry-vector registers. The result count is fixed by each operation. `addChain` returns one word per limb; semantic `shift64` requires explicit shifted-word, mask and conjunction results; the vector shift exposes its corresponding vectors and shared mask. The Keccak operations return 25 lane words and add 25 compiler-owned midpoint words. [Instruction schema](https://github.com/morgana-gpt/zoltraak/blob/ae3322c96fa1881bb77a3b4fd0c587a776113659/src/dsl/word.rs#L84-L145).

### Assertion

An **assertion** imposes a supported relation on [expressions](#expression) without declaring another result register. Assertions do not invoke an unrestricted host predicate. [Assertion schema](https://github.com/morgana-gpt/zoltraak/blob/ae3322c96fa1881bb77a3b4fd0c587a776113659/src/dsl/word.rs#L148-L167).

### Chiplet invocation and port image

A **chiplet invocation** is one statically selected local relation check. Its family, public parameters and ordered ports are fixed by compilation. A **port image** is an [expression](#expression) evaluated on the [component frame](#component-frame-and-register) and assigned to one port of one chiplet invocation. A port image may be a register, a constant or an affine combination of registers. A chiplet invocation is distinct from the execution-call metadata described [below](#outputs-resource-ports-and-calls). [Invocation representation and construction](https://github.com/morgana-gpt/zoltraak/blob/ae3322c96fa1881bb77a3b4fd0c587a776113659/src/dsl/word.rs#L1017-L1046).

| Quantity | Allocates primary committed words? | Example |
| --- | --- | --- |
| Input/result register | Yes, one word per declaration | `arithmetic_result_0` |
| Compiler-owned implementation word | Yes, one unnamed word per required auxiliary | Discarded final carry, zero-test inverse or comparison-difference limb |
| Port image | No additional register | `stack_top_1 XOR stack_lower_1 XOR arithmetic_result_1` |
| Named output or resource argument | No additional register | An OR result expressed from its inputs and AND overlap |
| Internal chiplet circuit value | Not a DSL register | A CodeByte mux intermediate |

The public F64-affine matrix produces port images from committed component frames. A second public tiling gathers those images into dense batches by chiplet tag. Images may be materialized in prover memory, but they are authenticated as derived values rather than independently chosen primary registers. A register can feed many ports without being committed again. [Matrix representation](https://github.com/morgana-gpt/zoltraak/blob/3c16bd07ebfbe6aa67856529522fec0f07ce93a6/src/word_chiplets/matrix.rs#L17-L24), [public tiling](https://github.com/morgana-gpt/zoltraak/blob/3c16bd07ebfbe6aa67856529522fec0f07ce93a6/src/word_chiplets/dyadic.rs#L28-L50), [authentication back to primary words](https://github.com/morgana-gpt/zoltraak/blob/3c16bd07ebfbe6aa67856529522fec0f07ce93a6/src/word_chiplets/protocol.rs#L360-L389).

The [opening specification](Word-chiplet-opening.md) defines how claims on these images are transported through both tilings and the matrix to the original word commitment, including the dense and factored closing paths. The opt-in [fused local-functional/T2 transport](../benchmarks/word-chiplets/results/2026-12-18-fused-transport-full/README.md) also passes its complete executable gate and preserves the mandatory matrix/T1/PCS suffix. It has a distinct pre-commitment key and does not change the default. [Matched arithmetic and connected-EVM measurements](../benchmarks/word-chiplets/README.md) describe the current mode tradeoffs.

## Supported instructions and assertions

In the signatures below, a, b, v and each array entry are [expressions](#expression). Parameters k, w and direction are public source parameters; dynamic amount/index arguments are word expressions. Integers are unsigned. [Exact operation constructors](https://github.com/morgana-gpt/zoltraak/blob/ae3322c96fa1881bb77a3b4fd0c587a776113659/ZoltraakEVM/ZkEvm/WordDsl.lean#L64-L85), [parameter validation and deterministic evaluation](https://github.com/morgana-gpt/zoltraak/blob/ae3322c96fa1881bb77a3b4fd0c587a776113659/src/dsl/word.rs#L376-L495).

| Instruction signature | Result and admission condition |
| --- | --- |
| `fieldMul(a,b)` | F64 product a·b; no integer range restriction. |
| `and64(a,b)` | Bitwise a AND b over all 64 positions. |
| `isZero64(v)` | Canonical whole-word flag 1 iff v = 0. One unnamed inverse and two FieldMul calls enforce v·inverse = 1 XOR flag and v·flag = 0. |
| `lessThan(a[],b[])` | Canonical whole-word flag 1 iff A < B; equal nonempty little-endian limb arrays of at most 64 words. Unnamed difference limbs and linked AddCarry constraints certify the borrow; one FieldMul checks the flag is 0 or 1. |
| `add64(a,b,carryOut)` | Result (a+b) mod 2⁶⁴. `none` discards final carry; `some false` requires a+b < 2⁶⁴; `some true` requires a+b ≥ 2⁶⁴. |
| `sub64(a,b,borrowOut)` | Result (a−b) mod 2⁶⁴. `none` discards borrow; `some false` requires a ≥ b; `some true` requires a < b. Lowering uses a + bitwise-NOT(b) + 1, whose final carry is the complement of borrow. |
| `addChain(a[],b[],subtract)` | Equal lengths n, with 1 ≤ n ≤ 64; little-endian limbs. Result is A+B or A−B modulo 2^(64·n). Final overflow/borrow is discarded. There is no per-bit carry vector; the final outgoing bit uses an unnamed implementation word. |
| `narrowMul21(a,b)` | Exact integer a·b; requires a,b < 2²¹, so result < 2⁴². This is not F64 multiplication. |
| `mask64(amount,kind)` | Requires amount < 64. `lowPrefix` returns 2^amount−1; `leftRetained` returns 2^(64−amount)−1. |
| `slice(v,k,w)` | Low w bits of v >> k; requires 0 ≤ k ≤ 64 and 0 ≤ w ≤ 64−k. Width zero returns zero. Result range follows from the local constraint. |
| `fixedShift(v,k,direction)` | Fixed logical shift with zero fill; left truncates modulo 2⁶⁴. For k ≥ 64 the result is zero. |
| `shift64(v,amount,direction)` | Three results `[shifted,mask,conjunction]`; logical shift with zero fill, left truncated modulo 2⁶⁴. Requires amount < 64. The extra two words are explicit deterministic auxiliaries, not hidden registers. |
| `codeByte(code[4],index)` | Requires index < 32. Result is `(code[index/8] >> (8·(index mod 8))) AND 255`, with little-endian words; result < 256. |

Fixed slices/shifts lower to local AND constraints with field-scaled result images; they do not treat bit projection as F64-linear. Semantic variable shifts use Mask64 + And64 + FieldMul64; dedicated Shift64 is absent from the runtime, with prior fixed-shifter comparisons retained as history. CodeByte remains its own shared Boolean GKR family. [Instruction lowering](https://github.com/morgana-gpt/zoltraak/blob/ae3322c96fa1881bb77a3b4fd0c587a776113659/src/dsl/word.rs#L508-L680).

| Assertion signature | Required relation |
| --- | --- |
| `and64(a,b,product)` | product = a AND b. |
| `fieldMul(a,b,product)` | product = a·b in F64. |
| `range(v,w)` | 0 ≤ w ≤ 64 and v < 2ʷ; width zero forces zero, width 64 admits every word. |
| `equal(a,b)` | Equality of the two word values. |

Range and equality assertions lower through AND. Even the vacuous width-64 assertion validates its expression. Narrow ranges always come from constraints, not role strings. [Assertion lowering](https://github.com/morgana-gpt/zoltraak/blob/ae3322c96fa1881bb77a3b4fd0c587a776113659/src/dsl/word.rs#L749-L798).

## Selected backend: arithmetic families and specialized Keccak

These numbers identify chiplet batches, not EVM opcode components or component visits. The arithmetic core has seven tags in six families and is integrated. The LE and BE Keccak-f interfaces add tags 17 and 18 respectively when a source contains that invocation, including a declared source with zero visits. Earlier nine-mode and four-form addition implementations are historical checkpoints, not the selected registry.

| Family | Selected batch tags | Ordered raw word ports | Relation |
| --- | --- | --- | --- |
| Field multiplication | 0 | a,b,product | F64 multiplication |
| Bitwise AND | 1 | a,b,product | 64 bitwise conjunctions |
| Addition | 2 | a,b,sum,outgoing,initial_residual | One fixed primitive below |
| Narrow integer multiplication | 11 | a,b,product | Exact 21×21→42 bits |
| Prefix masks | 12,13 | amount,mask | Low-prefix or left-retained mask, amount < 64 |
| CodeByte | 16 | code0,code1,code2,code3,index,result | One byte selected from 32 bytes |
| Keccak-f, LE words | 17, conditional | input 25, midpoint 25, output 25 | Two specialized twelve-round halves |
| Keccak-f, BE words | 18, conditional | input 25, midpoint 25, output 25 | Same rounds with a fixed BE packing convention |

The tag numbers remain sparse to preserve existing non-addition assignments. Dedicated left/right shifter tags 14/15 are excluded from the runtime registry; historical fixed-shifter comparison artifacts are retained separately. The source Signature binds these arithmetic families plus specialized Keccak-f. Ordinary callers use the fixed images() binding rather than numeric IDs. BigMul remains pending. [Current source signatures and binding](https://github.com/morgana-gpt/zoltraak/blob/093c3b573999b6b012abd202a893e855c42ea8e7/src/dsl/word.rs#L235-L270); [Keccak source/layout contract](Word-DSL-keccak.md).

### Single addition primitive

Every invocation has the fixed ports `[a,b,sum,outgoing,initial_residual]`; there are no runtime boundary modes. Let k = a XOR b XOR sum and g = ((a XOR k) AND (b XOR k)) XOR k. The relation checks carry propagation, g's top bit equals outgoing's low bit, and initial_residual's low bit is zero. Only the low bits of the last two ports have these boundary meanings.

The compiler derives `initial_residual` as an expression, not an unbound witness. For the first/scalar limb it uses k XOR expectedCin: expectedCin is zero for ADD and one for SUB expressed as a+NOT(b)+1. On interior limbs it supplies literal zero, since the preceding outgoing link already binds that incoming carry. There is no extra public flag or residual register.

The outgoing port is always linked. Nonfinal chain limbs use the next-k affine image. Checked scalar arithmetic uses its requested outgoing carry as literal zero/one. Modular Add64/Sub64 and the final AddChain limb instead use one [internal carry](#source-trace), outside named source results. Upper bits of that implementation word do not affect the decoded source behavior. [Single-primitive port construction](https://github.com/morgana-gpt/zoltraak/blob/ae3322c96fa1881bb77a3b4fd0c587a776113659/src/dsl/word.rs#L547-L613), [canonical carry generation](https://github.com/morgana-gpt/zoltraak/blob/ae3322c96fa1881bb77a3b4fd0c587a776113659/src/dsl/word.rs#L383-L419).

The source operation still says whether final carry/borrow is discarded or checked. It does not expose residual wiring or ask an author to supply an unconstrained carry result. Existing source results and output/resource expressions therefore retain their meanings.

### Variable shift construction

The semantic `shift64` instruction requires explicitly named result, mask and conjunction registers. The helper `Instruction.shift64` exposes those names as arguments. Let m be the mask, c the conjunction, r the shifted result and p = 1 XOR K(3)·m. The public field-affine layer derives p; it is not a sixth committed word. [Explicit source helper](https://github.com/morgana-gpt/zoltraak/blob/ae3322c96fa1881bb77a3b4fd0c587a776113659/ZoltraakEVM/ZkEvm/WordDsl.lean#L87-L98).

| Direction | Mask relation | AND relation | Field-product relation |
| --- | --- | --- | --- |
| Right | m = 2^amount−1 | c = input AND NOT(m) | p·r = c |
| Left | m = 2^(64−amount)−1 | c = input AND m | p·r = K(0x1b)·c |

Mask64 checks amount < 64. For right shift p = X^amount. For left shift p = X^(64−amount), with X⁶⁴ = K(0x1b), including amount zero. A scalar shift with two input registers therefore has five primary words and eight port images across Mask64, And64 and FieldMul64. Source authors can also use `mask64` directly and reuse its result in larger constructions. CodeByte keeps its dedicated protocol instead of expanding into this wrapper. [Shift lowering](https://github.com/morgana-gpt/zoltraak/blob/ae3322c96fa1881bb77a3b4fd0c587a776113659/src/dsl/word.rs#L649-L673).

Zero-test inverse and comparison-difference words are excluded from the [source trace](#source-trace), just like discarded carries. Their full values participate in their own relations; the discarded carry's unrestricted upper-bit policy does not apply to them. [Typed auxiliary roles](https://github.com/morgana-gpt/zoltraak/blob/9317f30aeb98bbab37af083721ed0f19e8898622/src/dsl/word.rs#L255-L268), [scalar constraints](https://github.com/morgana-gpt/zoltraak/blob/9317f30aeb98bbab37af083721ed0f19e8898622/src/dsl/word.rs#L668-L695).

## Keccak lane-word order

The [Keccak operation declarations](https://github.com/morgana-gpt/zoltraak/blob/ebb8aa61f044a6e788d0115992008e4eb34afa61/ZoltraakEVM/ZkEvm/WordDsl.lean#L93-L100) distinguish `keccakF`, which uses little-endian lane words, and `keccakFBE`, which uses big-endian lane words, with the first byte in the high eight bits. Both keep lane order x + 5y. Let B reverse the eight bytes of each of 25 words. The BE operation is B(KeccakF(B(input))), and its hidden midpoint is B(F12(B(input))), where F12 means the first twelve Keccak rounds. This is a fixed public operation choice, never a witness-provided byte-order flag.

Each invocation exposes 75 word images: 25 input expressions, 25 hidden midpoint words and 25 output words. It allocates 50 output/midpoint words; input expressions can reuse existing registers or affine views. A standalone source with 25 declared input words therefore has a 75-word physical frame. The native rounds remain LE; the distinguished protocol changes its packing basis and terminal word endpoints to match the BE interface. The main matrix remains F64-linear.

The [implemented BE boundary and complete gate](Word-DSL-keccak-big-endian-validation.md) record accepted proofs, rejected forgeries and byte-identical old LE streams. The [consumer validation](../benchmarks/word-chiplets/keccak-be-consumer-validation.json) additionally checks the actual package graph, all 69 fresh Lean modules, exact preservation of 350 old source records and exact old compiler layouts/image matrices. The separate [SHA3/sponge caller](Word-DSL-sha3-sponge.md) now binds actual opcode execution, byte-range histories, gas, padding and digest resumption in a connected complete-proof gate. Its account/code-root and transaction admission boundaries remain explicit.

## Callable

A **callable** is a helper interface declared by `Source.callable = some { name, arguments }`, with results projected by `Source.returns`. Several source conformations may implement the same callable name at equal argument/result arities. Physical advice is excluded unless explicitly included in the argument projection. A noncallable source uses `none`; zero-argument callables use an explicit empty argument array. [The linking definitions](Word-DSL-linking.md#definition-2-callable-and-conformation) state how the projections become receipts.

## Outputs, resource ports and calls

Named `outputs` are [expressions](#expression) returned to the host. `sends` and `receives` are nonempty tuples of expressions intended for resource/control matching. `calls` record a callee name, argument expressions and expected result expressions; `returns` describe the current component's callee-result interface. These declarations allocate no registers by themselves. [Source interfaces](https://github.com/morgana-gpt/zoltraak/blob/ae3322c96fa1881bb77a3b4fd0c587a776113659/src/dsl/word.rs#L170-L195).

The current evaluator computes these interfaces as metadata. It does not execute a callee recursively. `compile_library` resolves callees by explicit callable names and checks their logical argument/result arities, including agreement across conformations. `Compiled::images()` emits only local chiplet invocations: it does not add permutation/resource matching, a call tree, or public-input/output binding for those metadata fields. Consequently the current WordProgram local proof does not establish those global properties. [Library checks](https://github.com/morgana-gpt/zoltraak/blob/ae3322c96fa1881bb77a3b4fd0c587a776113659/src/dsl/word.rs#L862-L891), [metadata evaluation](https://github.com/morgana-gpt/zoltraak/blob/ae3322c96fa1881bb77a3b4fd0c587a776113659/src/dsl/word.rs#L948-L976), [local image emission](https://github.com/morgana-gpt/zoltraak/blob/ae3322c96fa1881bb77a3b4fd0c587a776113659/src/dsl/word.rs#L1017-L1046).

`dsl::word::link::program` compiles these source resource ports and explicit callable projections into a `PermutationPlan`; its [linking specification](Word-DSL-linking.md) describes boundaries and obligations. A separately supplied lower-level plan can also be attached with `WordProgram::new_with_permutation`. It binds mandatory typed tuple templates, counts and public boundary tuples before commitment; the product-tree claims use the shared W opening. The lower-level API does not automatically translate source interfaces. Neither API implements RAM/journaling rules or establishes call termination by tuple matching alone. [Explicit attachment](https://github.com/morgana-gpt/zoltraak/blob/829fda7e31cf7ec08c0e99d3152fb747b1ce71c3/src/word_chiplets/protocol.rs#L165-L182).

## Deterministic witness generation

Given input words, `evaluate` executes the fixed instruction list in order, appends named result words and the required implementation auxiliaries, projects the source trace, evaluates output/interface expressions, and checks native chiplet relations. Its `admitted` flag concerns those local relations only. `generate` returns an error when they fail. Diagnostic evaluation can still produce a rejected component frame; such a frame is not an admitted execution. The native checker is an oracle for development, not a cryptographic verifier. [Evaluator and generator](https://github.com/morgana-gpt/zoltraak/blob/ae3322c96fa1881bb77a3b4fd0c587a776113659/src/dsl/word.rs#L925-L1015).

The executable backend separately commits primary words, proves the registered chiplet relations, and authenticates their port claims through the public matrix and tilings. Arbitrary external storage/call behavior is not established by running the deterministic generator. [Backend proof stages](https://github.com/morgana-gpt/zoltraak/blob/3c16bd07ebfbe6aa67856529522fec0f07ce93a6/src/word_chiplets/protocol.rs#L285-L353).

## ADD/SUB construction walkthrough

The direct source uses the shared successful binary-stack constructor. Its 22 input registers have these roles. The shown widths are constrained packed fields or actual carrier widths, not narrower assumptions inferred from a name. [Input declarations](https://github.com/morgana-gpt/zoltraak/blob/ae3322c96fa1881bb77a3b4fd0c587a776113659/ZoltraakEVM/ZkEvm/WordDsl/PackedArithmetic.lean#L60-L78).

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

First, `addChain` declares four `arithmetic_result` limbs. ADD computes top+lower modulo 2²⁵⁶; SUB computes top−lower modulo 2²⁵⁶. For ADD's first limb the ports are `[stack_top_0, stack_lower_0, arithmetic_result_0, next_k, current_k]`, where each k is the corresponding affine input XOR input XOR result. That is five port images but only one newly declared result register. The final limb links its outgoing bit to an unnamed internal carry. SUB complements each right-input image and starts with carry one. [Arithmetic declarations](https://github.com/morgana-gpt/zoltraak/blob/ae3322c96fa1881bb77a3b4fd0c587a776113659/ZoltraakEVM/ZkEvm/WordDsl/PackedArithmetic.lean#L40-L44).

The common instructions then declare ten more result registers. [Bookkeeping and assertions](https://github.com/morgana-gpt/zoltraak/blob/ae3322c96fa1881bb77a3b4fd0c587a776113659/ZoltraakEVM/ZkEvm/WordDsl/PackedArithmetic.lean#L79-L104).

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

The component receives the old control tuple, two stack cells and a code cell. It sends the successor control tuple, the top stack cell at its updated timestamp, the arithmetic result in the second stack cell, and the unchanged code cell at its updated timestamp. These are intended resource semantics; their global matching remains the [metadata integration boundary](#outputs-resource-ports-and-calls). `code_size` is carried through; this local body alone does not prove code-boundary validity. [Tuple layouts](https://github.com/morgana-gpt/zoltraak/blob/ae3322c96fa1881bb77a3b4fd0c587a776113659/ZoltraakEVM/ZkEvm/WordDsl/PackedArithmetic.lean#L20-L24), [resource and output expressions](https://github.com/morgana-gpt/zoltraak/blob/ae3322c96fa1881bb77a3b4fd0c587a776113659/ZoltraakEVM/ZkEvm/WordDsl/PackedArithmetic.lean#L105-L120).

Each ADD/SUB visit therefore has 36 named source words: 22 inputs plus 14 results. One unnamed discarded carry brings the physical primary frame to 37 words. All eleven addition invocations have five port images, totaling 55; four AND invocations have 12 images and CodeByte has six. The total is 73 derived port images, not 73 extra committed registers. The source-trace projection still has exactly the original 36 named words. Native frontend checks confirm these physical/source/image counts and the source-trace projection; complete proof integration remains separate. AND/OR use the same constructor with four conjunction results instead; XOR uses affine outputs and needs no arithmetic-result registers. [Shared binary operations](https://github.com/morgana-gpt/zoltraak/blob/ae3322c96fa1881bb77a3b4fd0c587a776113659/ZoltraakEVM/ZkEvm/WordDsl/PackedArithmetic.lean#L26-L58).
