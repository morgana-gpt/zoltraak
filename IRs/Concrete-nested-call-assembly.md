# Closed nested CALL messages

Two finite witnesses assemble the published concrete PermCS library from root
message admission through an ordinary child CALL, persistent storage, logs,
child return, rollback, state authentication and public output. Both close at
literal public claims. A component is a fixed matrix and its ports; a visit is
one instance; a family is a collection. This description records actual assembly
of the existing components; it introduces no component, acceptance predicate,
interpreter, source test or refinement proof.

## Definition 1. Message and public boundary

An admitted message is the literal CALL request after the transaction prelude.
The public old state root denotes the state at this message boundary. Transaction
prelude validation and charging precede this interface. The request supplies
caller 456, target 777, value 0, gas 1000000, initial clock 10, literal input `nested`
at immutable offset 31, and literal environment and initial warmth sets.
The target 777 and caller 456 are initially warm; child 888 and its storage slot 7
are initially cold.

The exact incoming boundary consists only of normalized message 89,
environment authorization (channel flag 90) and auxiliary 101 claims, persistent-root claim 100 and global
allocator 27. The outgoing boundary contains only expected summary 95, expected
committed-event claims 96 and the advanced allocator 27. There are no exposed
RAM/KV endpoints, code manifests, parsed-node summaries, storage child work,
frame/return tokens, log metadata, journal head or private continuations.

The independent claim and physical frames are checked by the published
[whole-message API](https://github.com/morgana-gpt/zoltraak/blob/834dc7e67bd0b5799f65f8bf8ad46efbf3712f72/IRs/Concrete-message-witness.md#L70-L117).
The claim fixes admission, both persistent roots, allocator endpoints and
expected summary/events. Expected public values are supplied before checking
the frames, rather than inferred from their outputs.

## Definition 2. Authenticated programs and initial state

Parent 777 has nonce 1, balance 100, empty storage and this 26-byte program:

```text
600160006000600060036103786200c350f160015360026000f3
```

It calls 888 with value 3 and requested gas 50000, empty input and a one-byte
output buffer at RAM offset 0. After the CALL it writes the returned success
bit at RAM offset 1 and returns the two bytes at offsets 0…1.

Child 888 has nonce 1, balance 10 and storage slot 7=5. Its 20-byte program is:

```text
600960075560ab60005360016000a060016000f3  (RETURN)
600960075560ab60005360016000a060016000fd  (REVERT)
```

The child writes slot 7=9, writes byte 0xab at RAM offset 0, emits LOG0 of that
one byte, then returns or reverts with the same one-byte view. These are two
different authenticated child images; each message uses its own corresponding
initial trie root. Caller 456 has nonce 1, balance 1000 and empty code/storage,
and remains an untouched account frontier. Its balance is never added as an
extra authenticated execution endpoint.

The real root catalogue declares both code images. The scanner constructs raw
code, jump-destination bitmap and properties; native Keccak binds the supplied
bytes to their digests. Actual hash/size manifests bind both initial and final
account metadata to the old/new trie code hashes. Their readonly histories
advance 0→1→2 and close against the genuine hashed-code declarations. No linear
code-loading completion (channel flag 40) result is consumed twice, and no code handle or size is inferred
only from an empty-hash convention.

## Definition 3. Child checkpoint and resource effects

Actual [CALL preparation](https://github.com/morgana-gpt/zoltraak/blob/2dda57ab3fd8951af0cd29d9847b60092e87ad94/ZoltraakEVM/ZkEvm/Circuit/CallOpcodes.lean#L22-L164)
reads seven stack arguments, reserves the result slot, charges memory growth
immediately and caches the actual parent successor byte. Account resolution
warms 888 and journals that change at index 0 before child entry.

Actual [child entry](https://github.com/morgana-gpt/zoltraak/blob/2dda57ab3fd8951af0cd29d9847b60092e87ad94/ZoltraakEVM/ZkEvm/Circuit/CallEntry.lean#L83-L309)
saves child mark 1, journals parent/child balance updates at indices 1/2,
allocates a distinct fresh child frame, initializes its cold context and starts
its authenticated code. The child receives ADDRESS 888, CALLER 777, CALLVALUE 3,
empty calldata, zero refund and its own initially zero RAM/stack histories.

Cold SSTORE journals slot warmth at index 3 and current slot value at index 4.
LOG0 journals log count at index 5, stages six coupled metadata cells, allocates
a fresh snapshot owner and uses the actual copy engine to snapshot byte 0xab.
The journal head is 6 at child halt.

Actual [frame return](https://github.com/morgana-gpt/zoltraak/blob/0fb0516220c8243399b0e37ca4ec20a04d3af97c/ZoltraakEVM/ZkEvm/Circuit/FrameReturn.lean#L48-L163)
consumes the child token, halt and coupled saved parent context. RETURN keeps
head 6 and writes parent result 1. REVERT executes five real rollback visits,
restoring in order log count, storage value, slot warmth, child balance and
parent balance, stopping at mark 1. The target 888 warmth acquired before the
mark remains 1. REVERT writes parent result 0 and still copies the returned
byte 0xab. The parent subsequently returns `ab01` or `ab00` and succeeds.

|Property after parent execution|Child RETURN|Child REVERT|
|---|---:|---:|
|Parent balance|97|100|
|Child balance|13|10|
|Current slot 7|9|5|
|Original slot 7|5|5|
|Child account warmth|1|1|
|Child slot warmth|1|0|
|Committed log count|1|0|
|Parent result bytes|ab 01|ab 00|
|Parent status/refund|0/0|0/0|
|Journal head before root retirement|6|1|
|Root settlement clock|48|53|

## Definition 4. Independent gas and public results

The child receives 52300 gas: the requested 50000 plus 2300 value stipend. Its
program costs 5413: six gas for the first two pushes,5000 for cold SSTORE,
twelve for two pushes and expanding MSTORE8,389 for two pushes and one-byte
LOG0, and six for its final pushes. RETURN and REVERT cost no additional gas
with the already paid memory. Both child halts therefore retain 46887 gas.

The parent spends 21 gas preparing its seven arguments,3 on memory expansion,
and 11600 on cold CALL access and value transfer. Its retained gas is 938376.
Adding the child's 46887 gives 985263; the tail costs 12, so the independent
expected unused gas is 985251 in both messages. The public summary fixes
status 0, refund 0, output length 2 and Keccak(`ab01`) or Keccak(`ab00`).

The RETURN message additionally fixes exactly one event at index 0: address 888,
zero topics with four padded-zero topic words, data length 1 and Keccak(0xab).
The REVERT message fixes no event. Its undone metadata and snapshot may remain
allocated internally, but final log count 0 exposes no reverted event.

## Definition 5. State and lifetime closure

Independent Python canonical RLP/secure-trie construction supplies the roots;
actual trie components, decoders and native Keccak authenticate the account
and storage endpoints. The child storage root changes from
`29ab9b8176a42d9638f36a91b036e636004e6757ffcb8610e6f65236c3fcec9e`
to `0e48aab1b2e9216cfd369f95ea15f3b33e1c7770ec2aa418d5874557d3a25bee`
on RETURN and stays unchanged on REVERT.

The RETURN account roots are:

```text
old dfb39806023a595228b58fc2d86adf42f05e7088eb3d20d375ca51a752c032ed
new 7b022c1819ad6ddac2c81e0873ca175fbff360a20cf6cdce2cf9dbda4b2f6405
```

For the REVERT image both account roots equal:
`3b3a6b1f5711fe447dd06f6c034df56e5438f53b89e21e39039e89675626f2e7`.

The account traversal owns the actual touched balance/metadata histories and
lifecycle 22 endpoints. Its delegated storage traversal consumes all emitted
storage work and binds actual current 11/original 15 endpoints. Raw node buffers,
references 78, lazy views 85 and decoded leaves 79 close internally. Warmth and
input/environment histories close through the real auxiliary declaration API.

All frame RAM, stack, cold context, journal cells, raw code, properties, bitmap,
log metadata and snapshot declaration promises use their actual final reader
endpoints. On RETURN the public binder advances six metadata cells together to
stamp 49 and the snapshot word to 50. On REVERT it consumes only count 0; staged
metadata still closes through its declaration. The parent output RAM closes at
its actual public-hash read stamp 48 or 53. Global owner allocation chains from
11900→11915 on RETURN and 12000→12010 on REVERT. No child frame is reused as an
immutable code handle or log snapshot.

## Definition 6. Measured executions and malformed variants

The exact reused 922-component source has SHA256
`c7a8af038ef29f20055958ec68a3d8ec2563b0548d6031271a18f2e913a75b55`
and comes from published library checkpoint 0fb 0516. Its distinguished native
Keccak permutations are counted separately from Boolean rows.

|Witness|Visits|Boolean rows|Boolean terms|Native Keccak permutations|
|---|---:|---:|---:|---:|
|Child RETURN|428|304949|1892440|17|
|Child REVERT|277|222735|1426711|11|
|Both|705|527684|3319151|28|

Both complete typed jobs pass. Thirty-eight malformed variants reject:
changed output/gas/status/roots/input/environment/warmth/event claims; omitted
actual resolver, return, copy, metadata declaration or rollback visits; and
locally valid forged private inputs. The latter include changing value 3→4,
redirecting child SSTORE context to the parent, fabricating prior log metadata,
and changing child mark 1→0. Their local matrices can execute, but the full
owned message/resource boundary fails. Reverted logs cannot be exposed by
changing the expected public event list.

Temporary artifacts use `/tmp/evm-call-nested-root-*`: assembly/negative scripts,
component runner, two stable physical frame files, two typed MessageWitness
jobs, individual and combined reports, cost CSV and summary. The published
`evm-components SOURCE message-witness JOB.json` command rechecks each typed
job against the exact library. These finite assemblies close the stated
admitted-message interfaces; universal compiler/EVM refinement remains separate.
