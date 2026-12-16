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
caller456, target777, value0, gas1000000, initial clock10, literal input `nested`
at immutable offset31, and literal environment and initial warmth sets.
The target777 and caller456 are initially warm; child888 and its storage slot7
are initially cold.

The exact incoming boundary consists only of normalized message89,
environment90 and auxiliary101 claims, persistent-root claim100 and global
allocator27. The outgoing boundary contains only expected summary95, expected
committed-event claims96 and the advanced allocator27. There are no exposed
RAM/KV endpoints, code manifests, parsed-node summaries, storage child work,
frame/return tokens, log metadata, journal head or private continuations.

The independent claim and physical frames are checked by the published
[whole-message API](https://github.com/morgana-gpt/zoltraak/blob/834dc7e67bd0b5799f65f8bf8ad46efbf3712f72/IRs/Concrete-message-witness.md#L70-L117).
The claim fixes admission, both persistent roots, allocator endpoints and
expected summary/events. Expected public values are supplied before checking
the frames, rather than inferred from their outputs.

## Definition 2. Authenticated programs and initial state

Parent777 has nonce1, balance100, empty storage and this26-byte program:

```text
600160006000600060036103786200c350f160015360026000f3
```

It calls888 with value3 and requested gas50000, empty input and a one-byte
output buffer at RAM offset0. After the CALL it writes the returned success
bit at RAM offset1 and returns the two bytes at offsets0…1.

Child888 has nonce1, balance10 and storage slot7=5. Its20-byte program is:

```text
600960075560ab60005360016000a060016000f3  (RETURN)
600960075560ab60005360016000a060016000fd  (REVERT)
```

The child writes slot7=9, writes byte0xab at RAM offset0, emits LOG0 of that
one byte, then returns or reverts with the same one-byte view. These are two
different authenticated child images; each message uses its own corresponding
initial trie root. Caller456 has nonce1, balance1000 and empty code/storage,
and remains an untouched account frontier. Its balance is never added as an
extra authenticated execution endpoint.

The real root catalogue declares both code images. The scanner constructs raw
code, jump-destination bitmap and properties; native Keccak binds the supplied
bytes to their digests. Actual hash/size manifests bind both initial and final
account metadata to the old/new trie code hashes. Their readonly histories
advance0→1→2 and close against the genuine hashed-code declarations. No linear
CodeReady40 result is consumed twice, and no code handle or size is inferred
only from an empty-hash convention.

## Definition 3. Child checkpoint and resource effects

Actual [CALL preparation](https://github.com/morgana-gpt/zoltraak/blob/0fb0516220c8243399b0e37ca4ec20a04d3af97c/ZoltraakEVM/ZkEvm/Circuit/CallOpcodes.lean#L22-L180)
reads seven stack arguments, reserves the result slot, charges memory growth
immediately and caches the actual parent successor byte. Account resolution
warms888 and journals that change at index0 before child entry.

Actual [child entry](https://github.com/morgana-gpt/zoltraak/blob/0fb0516220c8243399b0e37ca4ec20a04d3af97c/ZoltraakEVM/ZkEvm/Circuit/CallEntry.lean#L83-L307)
saves child mark1, journals parent/child balance updates at indices1/2,
allocates a distinct fresh child frame, initializes its cold context and starts
its authenticated code. The child receives ADDRESS888, CALLER777, CALLVALUE3,
empty calldata, zero refund and its own initially zero RAM/stack histories.

Cold SSTORE journals slot warmth at index3 and current slot value at index4.
LOG0 journals log count at index5, stages six coupled metadata cells, allocates
a fresh snapshot owner and uses the actual copy engine to snapshot byte0xab.
The journal head is6 at child halt.

Actual [frame return](https://github.com/morgana-gpt/zoltraak/blob/0fb0516220c8243399b0e37ca4ec20a04d3af97c/ZoltraakEVM/ZkEvm/Circuit/FrameReturn.lean#L48-L163)
consumes the child token, halt and coupled saved parent context. RETURN keeps
head6 and writes parent result1. REVERT executes five real rollback visits,
restoring in order log count, storage value, slot warmth, child balance and
parent balance, stopping at mark1. The target888 warmth acquired before the
mark remains1. REVERT writes parent result0 and still copies the returned
byte0xab. The parent subsequently returns `ab01` or `ab00` and succeeds.

|Property after parent execution|Child RETURN|Child REVERT|
|---|---:|---:|
|Parent balance|97|100|
|Child balance|13|10|
|Current slot7|9|5|
|Original slot7|5|5|
|Child account warmth|1|1|
|Child slot warmth|1|0|
|Committed log count|1|0|
|Parent result bytes|ab01|ab00|
|Parent status/refund|0/0|0/0|
|Journal head before root retirement|6|1|
|Root settlement clock|48|53|

## Definition 4. Independent gas and public results

The child receives52300 gas: the requested50000 plus2300 value stipend. Its
program costs5413: six gas for the first two pushes,5000 for cold SSTORE,
twelve for two pushes and expanding MSTORE8,389 for two pushes and one-byte
LOG0, and six for its final pushes. RETURN and REVERT cost no additional gas
with the already paid memory. Both child halts therefore retain46887 gas.

The parent spends21 gas preparing its seven arguments,3 on memory expansion,
and11600 on cold CALL access and value transfer. Its retained gas is938376.
Adding the child's46887 gives985263; the tail costs12, so the independent
expected unused gas is985251 in both messages. The public summary fixes
status0, refund0, output length2 and Keccak(`ab01`) or Keccak(`ab00`).

The RETURN message additionally fixes exactly one event at index0: address888,
zero topics with four padded-zero topic words, data length1 and Keccak(0xab).
The REVERT message fixes no event. Its undone metadata and snapshot may remain
allocated internally, but final log count0 exposes no reverted event.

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
lifecycle22 endpoints. Its delegated storage traversal consumes all emitted
storage work and binds actual current11/original15 endpoints. Raw node buffers,
references78, lazy views85 and decoded leaves79 close internally. Warmth and
input/environment histories close through the real auxiliary declaration API.

All frame RAM, stack, cold context, journal cells, raw code, properties, bitmap,
log metadata and snapshot declaration promises use their actual final reader
endpoints. On RETURN the public binder advances six metadata cells together to
stamp49 and the snapshot word to50. On REVERT it consumes only count0; staged
metadata still closes through its declaration. The parent output RAM closes at
its actual public-hash read stamp48 or53. Global owner allocation chains from
11900→11915 on RETURN and12000→12010 on REVERT. No child frame is reused as an
immutable code handle or log snapshot.

## Definition 6. Measured executions and malformed variants

The exact reused922-component source has SHA256
`c7a8af038ef29f20055958ec68a3d8ec2563b0548d6031271a18f2e913a75b55`
and comes from published library checkpoint0fb0516. Its distinguished native
Keccak permutations are counted separately from Boolean rows.

|Witness|Visits|Boolean rows|Boolean terms|Native Keccak permutations|
|---|---:|---:|---:|---:|
|Child RETURN|428|304949|1892440|17|
|Child REVERT|277|222735|1426711|11|
|Both|705|527684|3319151|28|

Both complete typed jobs pass. Thirty-eight malformed variants reject:
changed output/gas/status/roots/input/environment/warmth/event claims; omitted
actual resolver, return, copy, metadata declaration or rollback visits; and
locally valid forged private inputs. The latter include changing value3→4,
redirecting child SSTORE context to the parent, fabricating prior log metadata,
and changing child mark1→0. Their local matrices can execute, but the full
owned message/resource boundary fails. Reverted logs cannot be exposed by
changing the expected public event list.

Temporary artifacts use `/tmp/evm-call-nested-root-*`: assembly/negative scripts,
component runner, two stable physical frame files, two typed MessageWitness
jobs, individual and combined reports, cost CSV and summary. The published
`evm-components SOURCE message-witness JOB.json` command rechecks each typed
job against the exact library. These finite assemblies close the stated
admitted-message interfaces; universal compiler/EVM refinement remains separate.
