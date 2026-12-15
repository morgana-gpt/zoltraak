# Three IRs and their lowering witnesses

The prototype starts with a function. The first lowering chooses how components check that function. The second lowering chooses how components check resource operations. The two proofs meet at a list of numbered requests and replies.

| IR | What is specified | What the implementer supplies |
|---|---|---|
| [Deterministic IR](#deterministic-ir) | A function and the meaning of its requests | A [function witness](#function-witness) for each function |
| [IR4](#ir4) | A component network using an abstract resource protocol | A [resource witness](#resource-witness) for that protocol |
| [Plain RCS](#plain-rcs) | Fixed ports, local checks and one permutation constraint | Both witnesses have been linked |

The [composition theorem](#composition-theorem) is proved in Lean. It applies to each supplied pair of witnesses. A [reference service](#reference-service) provides the resource witness for the [frame manager](#frame-manager). No EVM instruction semantics are assumed.

## Deterministic IR

### Pure function

For f ∶ A → B a call is a pair (a, b). The [graph of f](../ZoltraakEVM/ZkEvm/Lowering/Pure.lean#L11-L19) consists of exactly the pairs with b = f(a). A batch is a list of calls. A batch is valid if every call belongs to the graph. Calls can repeat.

### Script

A function that uses resources maps its argument to a [script](../ZoltraakEVM/ZkEvm/Deterministic.lean#L10-L27). A script has three constructors.

* `pure result` returns the result.
* `ask request next` obtains a reply of type Reply(request) and continues with next(reply).
* `reject` has no successful execution. A modeled fault can instead be returned as a result.

The script is a pure Lean value. It can choose its second request from the first reply. Each path is finite. This definition imposes no fixed number of requests across arguments.

### Handler

A [handler](../ZoltraakEVM/ZkEvm/Deterministic.lean#L29-L40) maps a request q and resource state s to either failure or a unique pair (reply, s′). The resource state contains the data managed by the handler. The function keeps frequently used values in its arguments and local computations.

### History

A history is the ordered list of pairs (request, reply) in one invocation. [Local](../ZoltraakEVM/ZkEvm/Deterministic.lean#L42-L47) means that giving the script those replies causes it to issue exactly those requests and return the specified result. The replies may still be wrong. Replaying the history with the [handler](#handler) checks every reply and resource state change.

### Claim

A [claim](../ZoltraakEVM/ZkEvm/Lowering/Protocol.lean#L71-L80) is (argument, result, initial resource state, final resource state). It holds when executing the [script](#script) from the initial resource state with the chosen [handler](#handler) returns the result and final resource state.

## IR4

### Component and visit

A component is a tag with fixed numbers of sends and receives and a local check. A visit supplies the tag, local data and actual messages for one use of a component. A [network](../ZoltraakEVM/ZkEvm/Lowering/Network.lean#L8-L43) has finitely many tags. It accepts inputs I and outputs O if some finite list of visits satisfies all four conditions.

1. Each visit passes its local check and uses exactly the declared port counts.
2. The consumed inputs are a permutation of I.
3. The produced outputs are a permutation of O.
4. Private sends are a permutation of private receives.

All permutations count multiplicities. The list order of visits carries no execution semantics. A function may use a single visit, parallel visits or a bespoke network.

### Protocol

A [protocol](../ZoltraakEVM/ZkEvm/Lowering/Protocol.lean#L11-L25) specifies a domain of message lists and a predicate on those lists. The domain describes which lists the client can emit. The predicate describes which of them the resource must accept.

### Packet

For a [history](#history) of length n, [packetization](../ZoltraakEVM/ZkEvm/Lowering/Protocol.lean#L82-L93) labels each pair by its position 0 through n − 1 and adds one packet at n carrying both resource state endpoints. Even an empty history has this last packet. The interaction [protocol](#protocol) admits any permutation of such packets into its domain. It accepts exactly when the [handler](#handler) can replay that history between the endpoints. The numbering uniquely fixes both history and endpoints.

### IR4 acceptance

An [IR4 program](../ZoltraakEVM/ZkEvm/Lowering/Protocol.lean#L46-L57) consists of a client [network](#component-and-visit) and a proof that every possible output on a singleton claim lies in the [protocol](#protocol) domain. It accepts c iff there exists M such that the client accepts ([c], M) and the protocol accepts M.

## First lowering

### Function witness

For each function F supply a client network C and prove the following [equivalence](../ZoltraakEVM/ZkEvm/Lowering/Protocol.lean#L96-L100) for every [claim](#claim) c and message list M.

C accepts ([c], M) ⇔ there exists a [history](#history) h local to F(c.argument) with result c.result and M is a permutation of the [packets](#packet) for c and h.

This proof is independent of the handler. In particular it covers local histories with incorrect replies. [The first lowering theorem](../ZoltraakEVM/ZkEvm/Lowering/Protocol.lean#L106-L126) derives the domain proof and proves IR4 acceptance equivalent to execution. The two sides must agree on the history because they see the same numbered packets.

### One-shot conformation

A conformation is one implementation choice for a function. In a [one-shot family](../ZoltraakEVM/ZkEvm/Lowering/Choice.lean#L62-L101) a single visit consumes the claim and emits a fixed number of request packets plus the endpoint packet. The conformation has a guard and a local relation. The `one_shot` tactic splits validity into three goals.

1. Every tuple satisfying the relation has a local history, even if the guard is false.
2. Every local history satisfies at least one guard.
3. For every local history satisfying a guard, the corresponding relation holds and the history has the declared length.

Guards can overlap and inspect later replies. The prover may choose a cheap conformation using lookahead. Soundness must hold for every choice. [Pure conformations](../ZoltraakEVM/ZkEvm/Lowering/Pure.lean#L95-L126) use argument guards and graph equality. The tactic is `pure_conformations`. Both tactics expose the obligations for the supplied relations.

### Parallel calls

A [pure witness](../ZoltraakEVM/ZkEvm/Lowering/Pure.lean#L11-L25) proves exact acceptance for every batch of [pure calls](#pure-function). This handles repeated arguments and prevents different calls from making a false batch pass by exchanging private messages.

For a [parallel decomposition](../ZoltraakEVM/ZkEvm/Lowering/Pure.lean#L32-L83), a parent visit emits child calls. The tactic `parallel_calls` asks for two proofs. Every enabled visit whose children are correct must have a correct parent. Every correct parent must admit an enabled visit with correct children. Lean lifts these proofs to batches and installs the child witness. Siblings require no simulated call stack.

A [caller using resources](../ZoltraakEVM/ZkEvm/Lowering/Helpers.lean#L90-L111) can emit both packets and pure calls. Prove the [function witness](#function-witness) equivalence assuming the emitted calls satisfy the helper graph. Installing the pure witness discharges this assumption. The current relay costs one extra visit per forwarded packet. Other decompositions, including loop unrolling, can supply a function witness directly.

## Second lowering

### Resource witness

For a [protocol](#protocol) P supply a service network S and prove for **every** M in the domain of P that S accepts (M, []) ⇔ P accepts M. This includes false claims. A [reduction](../ZoltraakEVM/ZkEvm/Lowering/Protocol.lean#L21-L44) to a lower protocol Q can instead emit a list N. It must preserve the domain for every possible emission and prove P accepts M iff some such N is accepted by Q. Installing a witness for Q then gives a witness for P.

### Inline resource witness

The [inline lowering](Inline.md) replaces logical outputs with checks and permutation ports inside each client visit. Its [scalar memory rule](Inline.md#scalar-memory) preserves the visit budget and uses no separate read or write components. The proof allows shared auxiliary components for other resources.

### Channel ownership

[Linking](../ZoltraakEVM/ZkEvm/Lowering/Network.lean#L54-L77) uses three disjoint tags for client private messages, shared messages and service private messages. Only the client can produce shared messages and only the service can consume them. These types enforce ownership even when both private payloads have the same type.

The [link theorem](../ZoltraakEVM/ZkEvm/Lowering/Network.lean#L187-L206) states that the linked network accepts (I, O) iff some M connects a client accepting (I, M) to a service accepting (M, O). Its proof partitions arbitrary visits by side and separates the three balances. In reverse it combines the two lists of visits. This is the separation rule used here. Ownership prevents interference. The [resource witness](#resource-witness) separately establishes what the service computes.

For programs that rely on specific numerical component IDs, use the [explicit component ID contract](#explicit-component-ids). It covers computed calls and [two-byte dispatch](#two-byte-dispatch).

### Plain RCS

[Installing the service](../ZoltraakEVM/ZkEvm/Lowering/Protocol.lean#L59-L65) leaves one external claim and no external outputs. The [adapter](../ZoltraakEVM/Integration/Lowering.lean#L12-L41) presents the linked network as an upstream typed AbstractPermCS program. Its local checks and a single permutation constraint now account for all messages. This target permits arbitrary Lean payloads and predicates. Encoding them as field elements and concrete RCS constraints remains separate work.

### Composition theorem

Given a [function witness](#function-witness) and a [resource witness](#resource-witness) for the chosen handler, [compile_rcs_iff](../ZoltraakEVM/Integration/Lowering.lean#L126-L131) proves that plain RCS accepts the claim iff the deterministic execution returns its stated result and final resource state. For a [pure function](#pure-function), [pure_rcs_iff](../ZoltraakEVM/Integration/Lowering.lean#L117-L121) gives b = f(a).

[Determinism](../ZoltraakEVM/Integration/Lowering.lean#L133-L141) follows for fixed argument and fixed initial resource state. Accepted witnesses can differ in their visits but must agree on result and final resource state. Replacing the initial resource state by a storage root would require a separate authentication theorem.

### Cost

[Capacity](../ZoltraakEVM/Integration/Lowering.lean#L82-L96) bounds visits per tag. If honest client and service witnesses for the same messages have at most a and b visits in total respectively, [a + b suffices](../ZoltraakEVM/Integration/Lowering.lean#L143-L154) as a common capacity. This conservative bound says nothing about message size or gate count.

## Frame manager

The [frame manager](../ZoltraakEVM/ZkEvm/Lowering/Manager.lean#L49-L80) is a deterministic [handler](#handler). One frame holds the local data for one active or suspended invocation. The active frame owns its cold fields, named RAMlets, named stacklets, immutable input and latest return data. Here “cold” means infrequently accessed context. EVM gas accounting for warm addresses and storage keys belongs to the application.

### Requests and replies

The [request and reply types](../ZoltraakEVM/ZkEvm/Lowering/Manager.lean#L16-L47) determine which replies can be supplied. A successful operation with no data returns Unit.

| Requests | Meaning |
|---|---|
| coldRead, coldWrite | Read or update a frame field by number. |
| ramRead, ramWrite | Read or update one address in a named frame memory. |
| replace, peek, height, reset | Return and replace the top prefix, inspect by depth, return length or clear a named stack. Excess removal and invalid depth fail. |
| ordinaryRead, ordinaryWrite | Access a shared map whose updates survive rollback. |
| transactionalRead, transactionalWrite | Access a shared map subject to rollback. |
| enter, leave, finish | Suspend the parent, resume the parent or close the root as described under [lifetime](#lifetime). |
| inputRead, inputSize | Read the input with zero padding or return its length. |
| returnRead, returnSize, clearReturn | Read within bounds, return the length or discard return data. |

### Lifetime

[Enter](../ZoltraakEVM/ZkEvm/Lowering/Manager.lean#L111-L116) checks the depth limit and saves the parent frame, continuation, destination and transactional map. The child starts with fresh local data and a snapshot of the specified parent memory region as input.

[Leave](../ZoltraakEVM/ZkEvm/Lowering/Manager.lean#L117-L134) discards the child frame, returns the saved continuation, exposes the full child output and copies the prefix that fits the destination. A fault requires empty output. Success keeps transactional changes. Revert and fault restore the saved map. An outer revert can therefore undo a successful child's changes.

The root uses finish with the same rollback rule. Further requests fail. A top-level application must additionally impose [Complete](../ZoltraakEVM/ZkEvm/Lowering/Manager.lean#L136-L144) to require a fresh root and a specified exit. Intermediate functions may leave the frame active.

### Reference service

The [reference network](../ZoltraakEVM/ZkEvm/Lowering/Reference.lean#L11-L37) uses one tag. Each visit consumes one packet and one private pair (index, resource state). An operation checks the handler transition and sends the next index and updated resource state. The endpoint visit checks the final resource state and sends (0, initial resource state). Private balance forces these transitions to agree in order.

For n requests the service [needs n + 1 visits](../ZoltraakEVM/ZkEvm/Lowering/Reference.lean#L124-L147), including the endpoint visit. Each private message carries the **entire resource state**, including maps. This proves the interface is implementable at the typed level. A compact implementation could use separate tagged balances for cells, stacklets and rollback journals. It would need the same [resource witness](#resource-witness). The [earlier slice hierarchy](README.md#earlier-slice-hierarchy) describes candidate constructions with [open proof obligations](Obligations.md).

## Explicit component IDs

### Channel

A [channel](../ZoltraakEVM/ZkEvm/Lowering/Ownership.lean#L8-L16) is either a data flag or a call destination. A call destination is a component ID. Calls and data have separate namespaces. A [network](#component-and-visit) can use local component tags while its implementation refers to fixed component IDs.

### Reservation

A [layout](../ZoltraakEVM/ZkEvm/Lowering/Layout.lean#L9-L23) assigns a distinct component ID to each local tag. The program reserves a set of IDs containing every installed ID **and every destination its internal calls can name**. An unused reserved ID is a hole. [Merging layouts preserves holes](../ZoltraakEVM/ZkEvm/Lowering/Layout.lean#L49-L58).

[Ownership](../ZoltraakEVM/ZkEvm/Lowering/Ownership.lean#L18-L25) also specifies a set of data flags. Each private message belongs to an owned channel. Only a component installed at ID d may consume a call to d. Coverage ranges over the entire declared private message type, so a prover's unsuccessful guesses count too.

### Connection

A [connection](../ZoltraakEVM/ZkEvm/Lowering/Ownership.lean#L31-L43) turns an explicit output of one network and input of another into a private channel of the combined program. It requires disjoint reserved IDs and disjoint private data flags. Data crossing the interface uses fresh flags. For calls across the interface, the callee reserves every destination expressible by the interface type. The caller gets permission to send through that interface. The callee checks the destination on receipt.

The [combined program](../ZoltraakEVM/ZkEvm/Lowering/Ownership.lean#L46-L80) owns both sets of reservations and the fresh flags. Further links must respect this union. [Final placement](../ZoltraakEVM/ZkEvm/Lowering/Layout.lean#L65-L80) assigns the chosen IDs to visits. A hole has no visit. The [placed composition theorem](../ZoltraakEVM/Integration/Lowering.lean#L161-L169) says that the resulting typed RCS accepts (I, O) iff some message list M connects a client accepting (I, M) and a service accepting (M, O).

### Two-byte dispatch

The preceding component emits a [jump](../ZoltraakEVM/ZkEvm/Lowering/Dispatch.lean#L9-L37) carrying a payload and a guessed high byte. The payload determines the fetched opcode. The destination is opcode + 256 × guess. Each [target](../ZoltraakEVM/ZkEvm/Lowering/Dispatch.lean#L53-L86) consumes a jump at its own ID and checks its conformation. No separate dispatcher visit is required.

For opcode 0x01 the [reservation](../ZoltraakEVM/ZkEvm/Lowering/Dispatch.lean#L39-L48) includes 0x0001, 0x0101, …, 0xff01, even if only two conformations exist. If every opcode can occur, all 65,536 two-byte IDs are reserved. The layout permits extra IDs above this range for unrelated components. A narrower payload type can restrict the possible opcodes.

[Dispatch equivalence](../ZoltraakEVM/ZkEvm/Lowering/Dispatch.lean#L88-L100) assumes every enabled conformation belongs to the fetched opcode. Under that assumption, some guess succeeds exactly when the original family accepts the payload and outputs. The proof concerns one dispatch. The typed model retains tagged messages and abstracts over byte fetching, physical message encoding and gate costs.
