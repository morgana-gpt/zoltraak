# Osaka MODEXP admission

This family authenticates the native address 5 input, parses its three length
words, enforces operand caps and charges exact gas. Its successful result is a
private funded cursor consumed by the [modular-exponentiation engine](Concrete-modexp-engine.md).
Admission alone does not produce a successful precompile halt.

## Definition 1. Input and private continuations

The incoming native request remains
`[30,run,frame,clock,5,0,0,gas,0,0,0]`, with canonical32-bit gas. The authenticated
cold record is namespace4/frame/key0x100, value
`[sourceOwner,sourceOffset,inputLength,sourceNamespace]`. Namespace0 is suspended
parent RAM; namespace2 is immutable root input. Owner, offset and original input
length remain64-bit. A nonempty extent must have a representable exclusive end;
empty offsets are preserved and ignored for access. Nonempty namespace0 input
cannot alias the output frame.

Flags120–122 are owned exclusively by this family, including every possible
emitted value. They are private continuations, never public admission:

|Flag|Complete tuple|
|---|---|
|120|`[120,run,frame,clock,gas,namespace,owner,offset,inputLength,baseLength4,exponentLength4,modulusLength4]`|
|121|`[121,run,frame,clock,gas,namespace,owner,offset,inputLength,bLen,eLen,mLen]`|
|122|Same12-word tuple as121, with advanced clock and charged remaining gas|

Each raw length has four EVM Word256 limbs, low limb first. Bounded lengths are
canonical11-bit scalars with value≤1024. The cap-success component receives raw120
with structurally zero high limbs, binding those bounds through the actual
message. No independent read/write service or resource namespace is added.

## Definition 2. Header, exceptions and gas

The header consists of three consecutive32-byte big-endian lengths. Missing
input bytes are zero, including when the header or exponent prefix is truncated.
The common full-header path has32 static alignments; one pooled short-header
component handles all inputs shorter than96 bytes. Actual source words retain
their values and advance strict timestamps. Inactive memory pairs cancel exactly.
The source descriptor fields and full source extents remain linked to the original
cold descriptor. The gas<500 component requires no source or descriptor reads.

[EIP-7823](https://eips.ethereum.org/EIPS/eip-7823#specification) limits each operand
length independently to1024 bytes and burns all gas on a violation. The pinned
[Geth cap ordering](https://github.com/ethereum/go-ethereum/blob/e75934e8178cf0f1d16b3713b59b6b324eb2e728/core/vm/contracts.go#L724-L750)
checks the cap before the empty-base/empty-modulus shortcut. Accordingly a cap
violation cannot bypass validation through an empty output. Upfront OOG and a
subsequent cap error have the same failure halt with zero remaining gas.

For x=max(bLen,mLen), w=ceil(x/8), let C=16 if x≤32 and C=2w² otherwise.
The actual first min(eLen,32) exponent bytes, padded within that length, form H.
Let I=max(16max(eLen−32,0)+max(bitLength(H)−1,0),1).
The quote is max(500,C·I), following
[EIP-7883](https://eips.ethereum.org/EIPS/eip-7883#specification) and the pinned
[Geth exponent-prefix/gas implementation](https://github.com/ethereum/go-ethereum/blob/e75934e8178cf0f1d16b3713b59b6b324eb2e728/core/vm/contracts.go#L588-L710).
For eLen<32, the exponent's numeric value is not its32-byte left-aligned window;
the circuit subtracts the exact trailing padding from that window's bit length.

One actual native full-product call simultaneously checks the square and quote:
`[w,0,C,0] × [w,0,I,0]` returns `[w²,0,w(C+I),0,C·I,0,0,0]`.
Explicit bounds enforce w≤128, C≤32768, I≤16127, w²≤16384,
w(C+I)≤6258560<2²³ and C·I≤528449536<2²⁹. Thus no carry can overlap the64-bit
coefficient slots. All zero limbs and coefficient hints belong to the same
18-word native receipt. False hints can pass a local Boolean matrix but leave
that receipt unmatched; complete permutation validation rejects them.

## Definition 3. Physical inputs and costs

Header input29 is `[run,frame,clock,gas,owner,offset,length,descriptorTS]`, four
EVM words at8…23, their timestamps24…27, and namespace selector28 (low bit maps
to0 or2). Raw cap input20 is the flag120 payload. Quote input24 is the flag121
payload11, two source EVM words11…18, timestamps19…20, and private
`square,cross,rawQuote` at21…23. Minimum-gas failure input4 is run/frame/clock/gas.

The38 components have52194 Boolean rows and285691 terms in total. Per visit:

|Component|Boolean rows|Native products|
|---|---:|---:|
|Minimum-gas failure|94|0|
|Full header, alignment0 / other|854 /978|0|
|Pooled short header|6619|0|
|Cap success / failure|33 /832|0|
|Quote normal / OOG|6722|1|

The generic short-header and quote windows/bit-length logic remain explicit
efficiency-review items. The largest new packet has21 words; the existing global52-word
limit remains sufficient.

## Definition 4. Executable open boundary

`modexp::admit` / `admit_json` take `AdmissionJob`: run/frame/clock/gas,
source namespace/owner/address/byte count, descriptor timestamp and actual memory
words. They run the real components and native product once. `AdmissionReport`
returns actual request, completion, lengths/quote when available, visit counts
and the initial/final endpoints of only the source/descriptor words actually
read. Those histories remain open for real declaration producers to close later.
A caller must consume122 with the full engine, or consume16 with ordinary
frame/root return handling. The coordinator is witness generation, not an
additional acceptance predicate or trusted quote oracle.

Actual on-disk matrix traces cover all32 full-header alignments and all32 pooled
short-header alignments; namespace0/2; empty ignored2⁶⁴−1 offset; full offsets
above2²⁶ and near2⁶⁴; huge original input extent;1024/1025 and high-limb caps;
cap-before-empty; short exponent padding; exact gas and OOG; maximal quote;
false native coefficient hints and coordinated cap metadata. Traces close the
complete padded request/source/descriptor/native-receipt boundary. Artifacts
remain in `.local/bitz/modexp/`; no source tests or proof-theorem campaign is added.

The engine binds the original view once, exposes only
min(inputLength, 96 + bLen + eLen + mLen) ≤ 3168 bytes and uses ranked narrow
cursors. It supplies successful exponentiation, stable declared-length output
and native halt. Its [integration status](Concrete-modexp-engine.md#executable-boundary-and-measured-cost)
separates those stages from complete public-message authentication and settlement.
