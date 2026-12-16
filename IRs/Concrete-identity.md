# Identity precompile for child calls

[Opcode guide](Concrete-opcodes.md) · [Terms and numeric labels](Concrete-opcodes.md#channel-flag-namespace-and-component-id) · [Implementation sources](Concrete.md#opcode-implementation-sources)

This [concrete library](Concrete.md) driver consumes the native-control packet produced by [CALL launch](Concrete-calls.md) for precompile address 4. It charges the identity price, copies its input to the fresh child's RAM and emits the ordinary [frame halt](Concrete-resources.md#exceptional-opcodes-and-halt). The [finite components](../ZoltraakEVM/ZkEvm/Circuit/IdentityPrecompile.lean) reuse the existing copy components; they introduce no new per-byte copy loop or resource-read service.

## Definition 1. Native child input

The native-control packet is (30, run, child frame, clock, 4, 0, 0, gas, 0, 0, 0). Its gas is below 2³². The child's cold frame value at key 0x100 is (source owner, byte offset, byte length, 0), describing an input view of suspended-parent RAM. CALL preparation/launch establish the affordable 26-bit range, the descriptor's relation to CALLDATASIZE, the fresh child owner and the suspension of its parent. This driver consumes that owned producer interface.

The source byte range and EVM word byte order are those of the [shared copy engine](Concrete-copy.md). Source values cannot change while the child runs. An empty input ignores its offset, even if the offset's 64-bit carrier is large. The copy case receives canonical 26-bit offset/length scalar fields in the descriptor record. The out-of-gas case authenticates the length while preserving the unused complete offset. Resource equality checks these fields against the actual descriptor; isolated kernel inputs alone are insufficient.

The driver covers native children produced by CALL launch. The separate [root identity adapter](Concrete-root-native.md) returns an immutable namespace 2 view and handles the full gas-affordable root length domain, including lengths beyond the EVM RAM limit. This child driver retains its CALL input contract. Authenticated root admission and final output binding remain separate.

## Definition 2. Charge and result

For input length L, the price is P(L) = 15 + 3·ceil(L / 32). Success requires gas ≥ P(L), returns all L input bytes unchanged and preserves gas − P(L). Failure returns exceptional frame status 2 and zero gas. These are the [identity operation](https://github.com/ethereum/go-ethereum/blob/e75934e8178cf0f1d16b3713b59b6b324eb2e728/core/vm/contracts.go#L476-L487) and [gas constants](https://github.com/ethereum/go-ethereum/blob/e75934e8178cf0f1d16b3713b59b6b324eb2e728/params/protocol_params.go#L175-L176) in the pinned reference implementation.

The native output copy does not charge EVM memory expansion. Its only EVM charge is P(L). The fresh RAM exists to retain immutable return data after the parent resumes. Returning a borrowed view of the parent's mutable RAM would let later parent writes change RETURNDATA, so the child-call path takes this snapshot.

An empty success emits status 0, empty output and gas − 15 immediately after reading the descriptor. An out-of-gas component authenticates the same descriptor and emits status 2 without RAM access or copy demand. These cases allocate no additional owner and make no shared-copy visits.

## Definition 3. Copy continuation

A nonempty successful entry emits the ordinary channel flag 17 [copy request](Concrete-copy.md) from its input view to byte zero of the child RAM. The copy ticket is the entry clock and its starting resource clock is one greater. Source and target owners are distinct by the CALL allocation invariant. The child is already allocated; no new global allocation is performed here.

The private continuation is (48, run, child frame, copy ticket, remaining gas, byte length). Its consumer receives that exact continuation and the matching channel flag 6 whole-copy completion, checks that the completion clock exceeds the ticket, and emits (16, run, child frame, completion clock, 0, remaining gas, child frame, 0, byte length).

The output is therefore a stable view of retired-child RAM. The existing CALL-return consumer can copy its requested prefix to the parent and preserve the complete slice as return data. On native out-of-gas, that consumer performs the ordinary child rollback. This driver performs no persistent state or journal writes.

CALL launch must supply the child RAM's declaration demand. Its chosen limit must cover ceil(L / 32) output words. The shared scratch declarations send their zero initial records and receive the final copied records. Extra undeclared RAM records would fail the global permutation equation. Child stack and cold-context declarations retain their existing launch obligations.

## Definition 4. Components and visit bound

Four physical component IDs implement the driver. Costs below exclude the shared copy and declarations.

| Component | Boolean rows | Witness words |
|---|---:|---:|
| Empty success | 193 | 10 |
| Nonempty copy start | 336 | 13 |
| Out of gas | 310 | 13 |
| Copy completion | 65 | 7 |

Each entry uses one cold-descriptor interaction. There are no stack, instruction-fetch or KV interactions. The longest driver tuple has twelve words. Existing global native receipts still determine the catalogue's 52-word maximum.

For a nonempty input put k = floor(L / 32) and r = L mod 32. With distinct source/target owners and target byte address zero, the actual maximal-batch coordinator uses k + 1 + 3·[k > 0] + 3·[r > 0] shared-copy visits. Adding entry and completion gives k + 3 + 3·[k > 0] + 3·[r > 0] visits. Here [condition] is one if the condition holds and zero otherwise. Declaration batches and their anchor are additional. Empty success and out-of-gas each need one driver visit.

## Refinement statements

The intended soundness statement is: for a well-formed native child input from CALL launch, closed owned memory histories and a valid shared-copy implementation, every complete accepted driver trace returns exactly the input bytes with the stated gas/status and stable output lifetime. The completeness statement constructs such a trace for every admitted native child input, with sufficient resource-clock capacity and the required RAM declaration demand. The visit bound is the expression in [Definition 4](#definition-4-components-and-visit-bound).

Proofs remain deferred for efficiency review. Temporary actual-kernel executions cover empty input, exact gas, insufficient gas, aligned/unaligned full words and tails, and close the driver/copy/halt resource boundary. They do not establish root native entry, global state authentication or full EVM equivalence.
