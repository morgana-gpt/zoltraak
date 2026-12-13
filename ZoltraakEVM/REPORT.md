# A message machine for the Zoltraak zkEVM

**Version 0.3 · Lean 4.36.0 · December 2026**

The most useful place to start is a single instruction. Read [TLoad.body](ZkEvm/TLoad.lean#L26), then [TLoad.expected](ZkEvm/TLoad.lean#L102), then [Integration.tload_iff](Integration/Evm.lean#L57). The first is the code the witness generator can run. The second describes the state change directly. The third connects that description to acceptance by Zoltraak’s bounded abstract permutation system, linked to a private service relation.

The central design decision is to give every resource **an operation set and a lifetime**. Stack and memory both die at the end of a call. They have different operations and separate correctness contracts. Storage survives a successful child call, yet a parent can still roll it back. Sealed byte strings have stable content for as long as an authorized handle remains usable.

## 1. Read one instruction from end to end

Take a live frame $f$ executing code from $B$ on behalf of storage owner $A$. Its operand stack, top first, is $[3,7]$. Transient slot $(A,3)$ contains $42$. The fragment starts just after fetching `TLOAD`, with 103 gas.

The body asks to pop. It receives `some 3`. It asks for transient slot 3. It receives 42. It asks to push 42. It returns `resume 3`. The selector sees the completed operations, picks version 3 and the predecessor sends the corresponding control ticket. At this point the stack is $[42,7]$. Reads leave the entire storage state, including every pending snapshot, untouched.

| Condition | Completed service events | Physical ID | Result |
| --- | --- | --- | --- |
| Gas below 100 | None | `0x005c` | Fault |
| Enough gas, empty stack | Height equals zero | `0x015c` | Fault |
| Enough gas, top $k$ | Pop $k$, read $v$, push $v$ | `0x035c` | Resume with $g-100$ gas |

We use the service count as the high byte for this example. Version 2 is absent. Other opcodes may use the high byte differently. The gas constant and static-read behavior are the [EIP-1153](https://eips.ethereum.org/EIPS/eip-1153) rules for this fragment.

Write $s$ for the entry service state, $t$ for the proposed exit state and $q$ for the claim about the instruction. Assuming the supplied frame is active and its stack has at most 1,024 words, the theorem is

$$
\operatorname{Linked}_{1}(s,t,q) \quad\Longleftrightarrow\quad
(q.\mathrm{output},t)=\operatorname{Expected}(s,q.\mathrm{input}).
$$

The 1 is a capacity **per component ID**. There is one boot occurrence and one body occurrence. Equality includes the suspended callers, every other frame, byte memory, immutable objects, storage and the fork extension. The two fault cases leave the services unchanged at this cut. The enclosing machine unwinds the frame. The successful case returns from the fragment, which is why its local edge ends in `halt` even though the EVM continues.

The proof proceeds through [request_iff](ZkEvm/TLoad.lean#L69), [exact_run](ZkEvm/TLoad.lean#L94), [generate](ZkEvm/TLoad.lean#L118) and [result_iff](ZkEvm/TLoad.lean#L135). [The table](ZkEvm/TLoadRows.lean#L41) and [coverage proof](ZkEvm/TLoadRows.lean#L69) then turn the same body into fixed-size components. [The fragment service](ZkEvm/TLoadRows.lean#L96) replays the interval between two supplied machine states. It would be wrong to initialize a fresh stack here. The proof assumes that the surrounding interpreter has selected this opcode and supplied the correct site. It does not authenticate a transaction or prove the whole dispatch loop.

## 2. What an opcode author writes

At the top, a finite [Script.Code](ZkEvm/Deterministic.lean#L12) has three forms. It can return a value, request a typed answer and continue, or reject an ill-formed execution. A genuine EVM fault or revert is a returned outcome. Rejecting it would lose completeness. Calls and loops are handled by the outer control machine, so an opcode body can stay finite.

For request type $Q$ and answer family $D$, a completed request is a pair $(q,a)$ with $a\in D(q)$. A handler $H$ either fails or maps a request and a service state to an answer and a successor state. One interpreter [runs the body](ZkEvm/Deterministic.lean#L32) and collects a transcript. A state-independent [local relation](ZkEvm/Deterministic.lean#L44) accepts transcripts by following the supplied answers. The generic theorem [Script.coupled](ZkEvm/Deterministic.lean#L87) is

$$
\operatorname{run}(H,s,p)=\operatorname{some}(r,t,E)
\quad\Longleftrightarrow\quad
\operatorname{Local}(p,r,E)\land\operatorname{Run}(H,s,E,t).
$$

The right-hand run checks each recorded answer through the handler. The forward direction produces all the local evidence needed by an honest prover. The reverse direction covers arbitrary answered transcripts. [Determinism](ZkEvm/Deterministic.lean#L121) follows by equality of successful function results. Two accepted typed transcripts from the same start state have the same output, final state and events. This allows different physical witnesses, including different internal memory certificates.

Two useful proof rules keep that statement local.

- [local_bind](ZkEvm/Deterministic.lean#L50) splits a compound body into adjacent subtraces at the returned intermediate value.
- [ports_iff](ZkEvm/Deterministic.lean#L136) transports the theorem to a wire encoding. Prove once for each request that the handler step agrees with replaying its emitted wire event. Injectivity of the encoding is unnecessary. The port relation existentially supplies a typed transcript mapping to the exact wire list.

For `TLOAD`, the request vocabulary is [pop, get and push](ZkEvm/TLoad.lean#L11). Its [emitter](ZkEvm/TLoad.lean#L34) translates an empty pop into a checked height claim. A prover cannot fabricate underflow on a nonempty stack. The [stack](ZkEvm/AccessProof.lean#L46) and [load](ZkEvm/AccessProof.lean#L62) rewrite lemmas hide the other services. A new storage proof system changes neither rewrite.

## 3. The logical representations

| Representation | What it can express | Safety and completeness boundary |
| --- | --- | --- |
| Typed opcode body | Ask, branch on replies, return, reject | [Execution iff local evidence and replay](ZkEvm/Deterministic.lean#L87) |
| Logical message machine | Continue, enter a child, resume, halt and emit an ordered list of effects | [One transition](ZkEvm/Reference.lean#L67) combines the local rule and the online manager |
| Abstract RCS | Select a fixed-port conformation, carry layout and pass the next ticket | [Selection preserves acceptance](ZkEvm/Pipeline.lean#L33) if every receiver is sound and the planner covers legal steps |
| Independently checked resources | Project the same ordered effects to resource histories | [Replacement](ZkEvm/Machine.lean#L116) preserves every observed reply and endpoint obligation |
| Unordered RCS visits | Balance tickets and numbered service messages | [Bus equivalence](ZkEvm/Bus.lean#L217) recovers an ordered run of all visits |
| Linked PermCS | Boot, numbered body components and a private service cut | [Message theorem](Integration/Evm.lean#L34) gives soundness and capacity-conditional completeness |

An [edge](ZkEvm/Dispatch.lean#L13) consists of source control, completed events and a destination. The latter either continues with new control or ends in a result. A [policy](ZkEvm/Pipeline.lean#L18) supplies a local predicate and a service. [Source acceptance](ZkEvm/Pipeline.lean#L22) requires a finite path from the claim input to the claimed result, and applies the service to the concatenated event lists. This rules out checking storage in component order when execution order differs.

A [component](ZkEvm/Components.lean#L17) is still an abstract relation. It has a family and a fixed effect count. Its [ports](ZkEvm/Components.lean#L10) contain control, incoming layout, an indexed vector of events, result or successor, and outgoing layout. A circuit can have private advice. Circuit realizability and the chosen arithmetization remain the component author’s responsibility. A fixed number of logical events does not bound the byte length of their payloads.

The interface to an external Lean EVM is [Reference.Model](ZkEvm/Reference.lean#L94). Supply a relation between reference states and pairs of local control and service state. [Reference.Local](ZkEvm/Reference.lean#L104) asks for related starts, a two-way simulation of a single transition, and agreement at the observable endpoint. [Reference.agreement](ZkEvm/Reference.lean#L110) then lifts to finite executions. A script saves duplicating execution and acceptance proofs inside the opcode. Agreement with an independently written fork model is a separate obligation.

## 4. Ownership and lifetimes

The [online manager](ZkEvm/Machine.lean#L63) is a product of six legs. Both parts of a product process the **same occurrence**. An event may emit zero or several actions on a leg. [Product replay](ZkEvm/Lifetime.lean#L43) and [projection replay](ZkEvm/Lifetime.lean#L73) justify checking the resulting lists separately. [Machine.split](ZkEvm/Machine.lean#L100) applies these laws to the whole message.

| Leg | API | Lifetime |
| --- | --- | --- |
| Control | Act, enter, leave | One active frame and a LIFO stack of suspended continuations |
| Operand stack | Replace a top window, peek, height | Fresh empty stack per frame |
| Byte memory | Read, write, expand, query size | Fresh zero memory per frame |
| Persistent and transient slots | Read or write a word | Shared by storage owner, rollback at each message boundary |
| Byte objects | Publish once, read many times | Globally stable contents for this execution |
| Fork extension | Application-defined steps | Shares the same rollback boundaries as storage |

The [boundary](ZkEvm/Machine.lean#L36) binds the initial stores, final predicates, root exit status and limit on suspended callers to the claim. This is the message after transaction preparation and before settlement. A real application must bind these denotations to authenticated state, initialize transient storage appropriately and carry the fork’s transaction-level data. The generic boundary cannot tell whether an application chose an adequate final predicate.

### 4.1 Frame-local resources

An opcode uses [Site](ZkEvm/Route.lean#L10) to name its current execution context. A stack operation has no operand that names another frame. A wire event includes an explicit ID. [The control transition](ZkEvm/Context.lean#L33) checks that every action names the current frame, a child takes the next fresh ID, and a return supplies the exact suspended parent and continuation. IDs grow monotonically. Depth slots can be reused.

For resource $A$, let $E_{A,f}$ keep just its actions in frame $f$, in order. Given valid control, the frame-local contract is

$$
\forall f\;\exists t_f,\quad
\operatorname{Run}_A(\mathrm{fresh}_A,E_{A,f},t_f).
$$

The endpoint $t_f$ is hidden. A caller’s projection can have a long gap while children run. [FrameLocal.online_iff](ZkEvm/FrameLocal.lean#L75) proves equivalence to an indexed online machine. It also covers IDs with an empty projection, for which the empty run suffices.

Three stronger theorems justify discarding local data.

- [fresh](ZkEvm/FrameLocal.lean#L177) proves the child sees its initial value, even when its owner and code coincide with the parent’s.
- [resume](ZkEvm/FrameLocal.lean#L190) proves the suspended caller’s value is unchanged across a checked entry, arbitrarily nested body and matching exit of any kind.
- [retired](ZkEvm/FrameLocal.lean#L221) proves the exited child has no subsequent projected actions. No clearing pass or observable final memory is required.

The online function from IDs to states is ghost state. A proof system can group the projections in one tagged memory argument, or use different arguments for stack and byte memory. It must enforce the same partition, order and replies.

### 4.2 Storage and rollback

The [key](ZkEvm/Calls.lean#L18) is $(\mathrm{area},\mathrm{owner},\mathrm{slot})$. It is independent of both frame ID and code address. [Child environment construction](ZkEvm/Calls.lean#L38) handles the four call kinds. A delegate call changes the code source while preserving owner, sender and value. [Site.access](ZkEvm/Route.lean#L18) derives the owner and excludes stores in static mode. The local opcode must bind the site to the control state and turn a prohibited store into an exceptional outcome. Handwritten wire relations must prove the same checks.

Every reversible service receives every marker, including scopes in which it has no ordinary actions. [The projection](ZkEvm/Lifetime.lean#L118) maps entry to save, success to release, and revert or fault to restore. [The root bracket](ZkEvm/Lifetime.lean#L99) adds one outer checkpoint and closes it according to the claimed exit. There is no extra choice of whether to commit.

For one slot initially equal to 7, save the root, write 8, save a child, write 9 and release the child. The live value is now 9. Restoring the root must still recover 7. [The journal invariant](ZkEvm/Journal.lean#L49) recovers every pending snapshot by undoing an appropriate prefix of the newest-first log. Dropping the child’s undo records on successful return would break this example.

[Expansion](ZkEvm/Journal.lean#L17) checks the guessed old value of each logged write by an ordinary read. Restore emits inverse writes without logging them again. [Journal correctness](ZkEvm/JournalProof.lean#L218) covers adversarial advice. [The executable journal](ZkEvm/JournalProof.lean#L281) computes that advice. The separate [rollback product law](ZkEvm/WorldProof.lean#L71) allows more reversible state such as access sets, logs and signed refund changes. The transaction-original slot used for metering must remain bound to the transaction baseline.

### 4.3 A nested call worth testing

The executable [callTrace](Tests.lean#L111) starts with the parent holding stack word 41, bytes $[7,7,7]$ at offset 21 and transient value 8 at slot 3. A delegate call creates frame 1. Its stack is empty, byte 21 reads zero and it writes 9 to the shared slot. It reverts with $[1,2,3]$. The caller requested two output bytes.

[Site.finish](ZkEvm/Route.lean#L43) emits the leave before any copy. The parent sees 8 again. Its stack still contains 41. Its bytes are $[1,2,7]$ after the copy. The separate returndata buffer is $[1,2,3]$. A fault instead returns no gas or bytes. This timing makes the copy a parent action and explains why it is compatible with the preservation theorem.

The caller must perform its own checks, gas reservation and output-region expansion before entry. The child’s reversible effects follow entry. The helper models CALL-family return. Creation, code deposit and failures that never enter a child require separate rules.

## 5. How the first backend discharges the contracts

[Machine.offline](ZkEvm/MachineOffline.lean#L13) gives the first implementation of five legs. The fork extension stays abstract. [offline_agrees](ZkEvm/MachineOffline.lean#L24) proves the six equivalences, and [substitute](ZkEvm/MachineOffline.lean#L35) applies to **any** abstract program using the wire type. The opcode modules can be compiled without importing this implementation.

### Operand stack

The logical stack is a list with the top at the head. [Stack.replace_iff](ZkEvm/Resources.lean#L34) characterizes a window replacement from $s$ to $t$ as

$$
\exists r,\quad s=x\mathbin{+\!+}r,\quad t=y\mathbin{+\!+}r,\quad |t|\le 1024.
$$

Here $x$ is the entire observed prefix. This makes the unchanged tail explicit. The [height theorem](ZkEvm/Resources.lean#L48) preserves the limit from any valid starting stack.

The [RAM translation](ZkEvm/StackRam.lean#L22) places the bottom at slot zero. At height $h$, replacing $m$ words by $n$ reads the old words top first, then writes the incoming words bottom first starting at $h-m$. It checks underflow before subtraction. A peek checks depth and reads one cell. A height observation needs no word access. [The invariant](ZkEvm/StackRam.lean#L36) constrains just the live prefix. [StackRam.correct](ZkEvm/StackRam.lean#L158) relates the projected stack history to a height cursor and an ordinary sparse word-memory certificate. It never asks a journal to preserve a popped word.

### Byte memory

The state is a total byte map initially zero, paired with an active size in words. [Growth](ZkEvm/Resources.lean#L89) for a slice of length $n$ at byte address $a$ leaves the size unchanged for $n=0$. Otherwise it takes $\max(w,\lceil(a+n)/32\rceil)$. The size request returns words. An `MSIZE` body must multiply by 32. Gas and arithmetic checks precede an expanding access.

[Zero initialization](ZkEvm/Resources.lean#L117), [reading back a write](ZkEvm/Resources.lean#L110) and [preservation outside the written range](ZkEvm/Resources.lean#L102) hold at arbitrary byte offsets. [Memory.run_iff](ZkEvm/Resources.lean#L167) separates size transitions from the concatenation of ordinary RAM byte operations. The baseline therefore spends $n$ byte accesses for a length-$n$ read or write. A packed word checker can replace this rule. It must preserve partial overwritten words, unaligned reads, size changes and all read replies.

### Sealed objects

An initial object map may contain authenticated code and transaction data. [Publication](ZkEvm/Resources.lean#L198) requires absence and installs a whole byte string at once. Reading a missing ID fails, even for the empty string. [Objects.stable](ZkEvm/Resources.lean#L204) proves that a known string never changes. [Objects.run_iff](ZkEvm/Resources.lean#L233) reduces publication to a checked absence read followed by a write. There is no fill phase, so there are no uninitialized positions to constrain.

The handle’s visibility is a different issue. An unpublished ID must be fresh. An opcode must justify the content it publishes and the handles it exposes. Reverting a call can revoke access by restoring a binding or discarding a frame. The immutable payload can stay allocated. The object service alone would allow a raw lookup by a guessed occupied ID. Local rules must enforce provenance wherever that matters.

### The common primitive

[History.collect](ZkEvm/History.lean#L25) joins the lists of primitive accesses emitted by individual steps. [MemoryBus.sparse](ZkEvm/MemoryBus.lean#L215) then characterizes an ordinary KV run by a timestamped multiset equation. Let $D$ be the keys touched by the trace. Row $i$ starts at time one or later, consumes $(k_i,p_i,u_i)$ with $p_i<i$ and produces $(k_i,i,v_i)$. A read requires both values to equal the reported reply. A write fixes $v_i$.

$$
\{(k,0,m_0(k))\}_{k\in D}\uplus\{(k_i,i,v_i)\}_i
\;=\;\{(k_i,p_i,u_i)\}_i\uplus\{(k,f_k,m_1(k))\}_{k\in D}.
$$

Keys outside $D$ must agree at the endpoints. The earliest remaining operation has to consume a current boundary token. Cancel one occurrence, update that token, and continue. This proves soundness without assuming all messages are distinct. The converse chooses the previous timestamp and value on each access. [Suspended callers](ZkEvm/History.lean#L107) use a checked depth cursor and the same primitive, with one write on entry and one read on exit.

The equation is exact, over mathematical timestamps. Distinct resources and frames need disjoint address spaces or authenticated tags in a shared physical argument. Timestamp bounds, the probabilistic reduction to a field check and state-root authentication require their own proofs.

## 6. Choosing a conformation

A [planner](ZkEvm/Dispatch.lean#L50) sees the incoming layout and one completed edge. For edge $e_i$ it chooses $(t_i,l_{i+1})=P(l_i,e_i)$. When emitting the preceding ticket the generator needs $t_i$, so it can buffer a completed edge. The first ticket comes from boot. [Stamping](ZkEvm/Bus.lean#L142) records the next tag for each continuing row.

Two obligations deliberately have different quantifiers.

- [Soundness at a tag](ZkEvm/Components.lean#L49) covers every accepted instance of that receiver. It checks the family, local relation and arity. The planner never occurs in this implication.
- [Coverage](ZkEvm/Dispatch.lean#L54) exhibits a legal choice at every admissible incoming layout and preserves the layout invariant. Accepted alternatives may overlap. The generator does not have to prove that an alternative was unavailable.

For the two-byte table, let $o$ be the opcode and $v$ the proposed version. The physical number is $o+256v$. The adapter puts boot at physical zero and stores body index $i$ at $i+1$. [Packing](ZkEvm/OpcodeId.lean#L20) subtracts that offset exactly once. The pair $(0,0)$ is reserved, so STOP needs a nonzero version. [A receiver](ZkEvm/OpcodeId.lean#L62) must have an installed entry. Empty entries reject. [The low-byte theorem](ZkEvm/OpcodeId.lean#L71) holds for arbitrary accepted witnesses.

[Fetch.dispatch](ZkEvm/Fetch.lean#L34) closes a further gap. Given the correct sealed object binding, a checked read at the supplied PC and the same selector byte on the receiver input, the low byte equals the code byte at that PC. [The fetch definition](ZkEvm/Fetch.lean#L11) returns zero beyond the byte string. The caller still has to establish the correct code handle, PC, adjacency and jump validity. The finite table expresses the numerical convention. No claim about the cost of registering unused IDs follows from that convention.

For exception or alignment variants use the same logical effect whenever possible. A later fusion can represent several edges by a [nonempty path](ZkEvm/Segments.lean#L12) with identical endpoints and concatenated completed events. [oneOr_exact](ZkEvm/Segments.lean#L57) shows that keeping all single steps and adding guarded $k$-step paths preserves acceptance. For a loop the guard can require every interior test to continue. Choosing a long path may require more lookahead than selecting one tag. No optimizer or path-search algorithm is part of the EVM model.

## 7. From ordered execution to bounded PermCS

The sequential spine is an ordering of **effects**. Proof rows can still be grouped by component. A [ticket](ZkEvm/Bus.lean#L11) binds local control, layout, tag, clock and effect cursor. A continuing visit increases the clock by one, even if it emits no events. It advances the cursor by its event count. A terminal visit emits the result at the final cursor.

[Linearization](ZkEvm/Spine.lean#L62) consumes one matching occurrence at a time. [Strict progress](ZkEvm/Spine.lean#L40) excludes a disconnected balanced cycle. [Packet uniqueness](ZkEvm/Bus.lean#L89) recovers the exact ordered events even when identical values occur repeatedly. [Projection.project](Integration/Projection.lean#L234) connects these results to the upstream `AcceptsWithin` relation by counting real visits, including exactly one boot.

The [linked relation](Integration/PermCS.lean#L57) existentially hides a private cut between the actual [PermCS control program](Integration/PermCS.lean#L37) and [the service predicate](ZkEvm/Bus.lean#L72). Thus the proved target is a control program **plus a checked service relation**. Compiling all the latter’s internal traces and variable-length helper work to bounded PermCS components remains open.

The main conditional theorem [Integration.message](Integration/Evm.lean#L34) can be read as two implications. Supply reference-step agreement, local receiver proofs, coverage, an initial layout invariant and [the six service laws](ZkEvm/Machine.lean#L108). Then for each claim $q$ and bound $N$,

$$
\operatorname{Linked}_N(q)\Rightarrow\operatorname{Reference}(q),
$$

$$
\operatorname{Reference}(q)\land\operatorname{SourceBound}_N(q)
\Rightarrow\operatorname{Linked}_N(q).
$$

[SourceBound](Integration/PermCS.lean#L88) checks the honest planner on every admissible source path for this claim. The weaker [fits](Integration/PermCS.lean#L61) predicate only requires one in-bound decorated witness at the lower boundary. Capacity does not weaken soundness.

### From gas to a visit budget

The [cost model](ZkEvm/Cost.lean#L11) assigns a positive price to each body tag for the capacity result, optional extra work to a visit, gross gas to an edge and nonnegative potential to control and layout. The [local obligation](ZkEvm/Cost.lean#L24) for the planner’s choice is

$$
p(t_i)+h_i+\Phi_{i+1}\le \alpha g_i+\Phi_i.
$$

[Summing along a run](ZkEvm/Cost.lean#L37) gives $\sum_i(p(t_i)+h_i)+\Phi_{\mathrm{end}}\le\alpha\sum_i g_i+\Phi_0$. If gross gas is bounded by $G$, [each tag](ZkEvm/Cost.lean#L53) satisfies $N_t p(t)\le \alpha G+\Phi_0$. [Integration.fromGas](Integration/Evm.lean#L17) supplies the adapter’s uniform capacity $\max(1,\alpha G+\Phi_0)$, including boot.

This is a proved implication. No numerical EVM rate has been established. Gas forwarded to a child and returned to the parent must not be charged twice. A zero-gas terminal row may spend reserved credit. A logged write can prepay at most one later undo write. To use outstanding obligations as potential, the relevant information must be visible in the accounting state or justified by a separate invariant. Helper visits still need their own capacity statement once those components exist.

## 8. What to change next

| Proposed change | Proof to supply | Proofs that stay intact |
| --- | --- | --- |
| Use a Twist-style stack | Prove fresh, per-frame stack history equivalence and apply [newStack](ZkEvm/Machine.lean#L127) | Memory, storage, opcode bodies |
| Use packed memory | Prove byte history and size equivalence and apply [newMemory](ZkEvm/Machine.lean#L131) | Frame lifetime, continuation and slot proofs |
| Replace the undo journal | Preserve all scoped slot replies and the final binding using [newStorage](ZkEvm/Machine.lean#L135) | Stack, memory, variant selection |
| Add an opcode | Define its body and response interpretation, prove its fork rule and install covering receivers | Resource projections and permutation reconstruction |

For a first full-message proof I would pin the external EVM model and prove a short dispatch loop containing `PUSH`, `TLOAD`, `TSTORE` and `STOP`, followed by one nested call with revert. This exercises the missing link between bytes, PC, environment and the next receiver. It also forces a concrete policy for entering and unwinding a child. The existing `TLOAD` proof is an interior fragment of that exercise.

### Reproduction and scope

The package uses Lean 4.36.0 and Std for the core. The optional integration uses the unmodified [AbstractPermCS module](https://github.com/morgana-proofs/zoltraak/blob/740f7bfdf3ae18d946541d7af6b239a729f94029/lean_model/RCSModel/AbstractPermCS.lean) on the Zoltraak `lean` branch at `740f7bfdf3ae18d946541d7af6b239a729f94029`. Commands from the project root are

```sh
lake build
lake env lean Tests.lean
lake env lean --run Differential.lean
sh check-adapter.sh /path/to/zoltraak/lean_model
```

The last command assumes a prepared upstream Lean workspace. With a compiled `RCSModel.AbstractPermCS` and its dependencies on `LEAN_PATH`, run `sh check-adapter.sh` without arguments. That is the mode used for the adapter audit. The tests include 72 executable guards. [The journal comparison](Differential.lean#L36) checks 290,400 attempted transitions over two Boolean keys, including invalid next commands and recovery of every pending snapshot. The general proofs quantify over arbitrary finite histories.

The scope is a verified representation, resource lowerings and an opcode fragment. The remaining application work includes selecting the full fork semantics, account and state-root authentication, transaction prelude and settlement, concrete service components, physical resource bounds and the cryptographic prover. No throughput or security measurement follows from these Lean proofs.

Related EVM rules include [delegation](https://eips.ethereum.org/EIPS/eip-7), [static execution](https://eips.ethereum.org/EIPS/eip-214), [revert](https://eips.ethereum.org/EIPS/eip-140), [return data](https://eips.ethereum.org/EIPS/eip-211), [original storage values](https://eips.ethereum.org/EIPS/eip-2200) and [scoped access sets](https://eips.ethereum.org/EIPS/eip-2929).
