# Ordinary integer division and remainder

This family implements EVM DIV04, SDIV05, MOD06 and SMOD07 at the concrete
opcode/stack/code interface. A component is a fixed matrix and its ports;
a visit is one instance; a family is a collection. Thirteen opcode components
and four new pure helper components implement these four bytes. The earlier
seven-component implementation remains in repository history.

The implementation reuses the checked32×32 integer product. Its bucket helpers use the unchanged32×32 leaf directly. Narrow and rare
next-fault helpers use the [recursive product backend](Concrete-integers.md#integer-product).
Proof integration remains deferred. [ADDMOD/MULMOD](Concrete-modular-opcodes.md)
are implemented; EXP remains ordinary arithmetic work in the full-library goal,
even though bigint-multiplication precompiles are excluded.

## Definition 1. Word semantics

A word is a value in [0,2²⁵⁶), represented by four64-bit limbs, low limb first.
Its signed interpretation s(x) is x below2²⁵⁵ and x−2²⁵⁶ otherwise. Results are
encoded modulo2²⁵⁶. The numerator n is the top stack word; divisor d is directly
below it. This operand order matches the EVM.

For d=0, all four operations return0. For d≠0, DIV returns floor(n/d), and MOD
returns n mod d. For signed operations, let a=|s(n)|, b=|s(d)| and
(q,r)=(floor(a/b),a mod b). SDIV restores the quotient sign; SMOD restores only
the numerator's sign. Signed division therefore truncates toward0.
The magnitude2²⁵⁵ is unsigned: SDIV(min256,−1) encodes the specified word2²⁵⁵.
Negative sign restoration preserves a zero magnitude as0.

## Definition 2. Control and successful step

Incoming [execution control](Concrete-resources.md#execution-control) is
`[2,opcode,run,clock,frame,code,PC,gas,height,codeSize,paidWords]`.
PC points immediately after the dispatched opcode. A successful binary step
requires gas≥5 and2≤height≤1024, subtracts5 gas, increments clock and PC, and
reduces height by1. Paid memory is preserved. Gas32 and height11 are canonical
computed values at the receive port; unused private high bits are pruned.

Namespace3/frame slots height−1 and height−2 contain n and d. Ordinary integer
components preserve n and replace d with the result, advancing both histories
to the incoming clock. The popped numerator slot is not deallocated.
Namespace5/code word floor(PC/32) supplies the actual next opcode byte. Active
reads require prior timestamps strictly below clock. Outside code the byte is
STOP0 and the unused code port cancels exactly.

Normal components emit the actual fetched byte. An undefined byte has no
ordinary consumer, so cannot close an optimistic execution. The shared
[completed-next-fault component](#definition-6-shared-failure-cases) implements
that case. Control carries no guessed ID or conformation byte.

## Definition 3. Checked divisor buckets and narrow operands

For an unsigned nonzero divisor magnitude D, bucket k means its highest nonzero
64-bit limb is k−1: 2⁶⁴⁽ᵏ⁻¹⁾ ≤ D <2⁶⁴ᵏ, where1≤k≤4. For signed operations D is
|s(d)|, never the raw negative word. Every nonzero magnitude has exactly one
bucket.

`opcode_family_unsigned_divmod_bucket_k` and
`opcode_family_signed_divmod_bucket_k` explicitly check that magnitude limb k−1
is nonzero and all higher magnitude limbs are zero. Each physical component
calls only its fixed `integer_divrem256_bucket_k`. Its private q4/r4 magnitude
hints are bound to the complete receipt. The interval check is necessary even
for n=0 because the total helper returns0 outside its bucket, as specified in
[Definition4](#definition-4-pure-integer-contracts).

`opcode_family_unsigned_divmod_64` requires actual zero-extended unsigned64
stack operands. `opcode_family_signed_divmod_64` requires actual sign-extended
signed64 operands. Complete canonical resource words enforce these domains,
avoiding384 upper-bit pin rows. These components call `integer_divrem64` on
unsigned magnitudes; irrelevant private upper limbs are pruned.

Narrow signed restoration never sign-extends a64-bit magnitude. It conditionally
negates the low64 bits and fills the upper192 bits only for a required negative
nonzero result. SDIV(min64,−1) therefore produces positive2⁶³. Wide bucket results
likewise structurally zero-pad unused magnitude limbs before256-bit restoration.
Thus SDIV(−2²⁵⁵,−2¹⁹²) produces positive2⁶³ despite its one-limb quotient.

Each sign/domain component pools quotient and remainder. Choice bit1 selects
remainder; signedness is static. The computed source byte4|(bit1<<1)|signedBit
admits only04/06 or05/07 at the receive port. Other private selector bits do
not change the source byte. Ten optimistic components cover two narrow domains
and eight sign/bucket cases.

## Definition 4. Pure integer contracts

`integer_divrem256_bucket_k` takes eight64-bit words N4/D4 and returns eight
Q4/R4 words. It returns ordinary Euclidean division inside its
[checked interval](#definition-3-checked-divisor-buckets-and-narrow-operands),
and (Q,R)=(0,0) outside it. Ordinary opcode callers must guard the true bucket;
a correct total helper alone does not establish ordinary division.

The relation computes interval validity from D. Invalid inputs normalize to
N=0,D=1. CPU advice supplies five words: 5−k quotient limbs and k remainder
limbs. The output structurally pads the unused limbs with literal0.
The CPU recipe reuses existing256-bit divrem advice and projects the five active
words; it does not determine acceptance. Known base advice dispatch precedes the
bucket advice, so obtaining base advice cannot recursively reenter fallback.

N<2²⁵⁶ and D≥2⁶⁴⁽ᵏ⁻¹⁾ imply Q<2⁶⁴⁽⁵⁻ᵏ⁾, and R<D fits k limbs. The
rectangular (5−k)×k64-bit product uses16/24/24/16 actual32×32 product calls.
Products and carries are inlined into each helper. There is no additional
product helper ID or witness-selected pure target.

The relation checks QD+R=N across all320 bits, with the high64 numerator bits
zero, and separately checks R<D. Structural operand widths alone imply no
320-bit overflow: with a=64(5−k), b=64k,
(2ᵃ−1)(2ᵇ−1)+(2ᵇ−1)=2³²⁰−2ᵃ <2³²⁰. No discarded carry can conceal a false
reconstruction. These equations force Q=R=0 for normalized invalid inputs.
They use Boolean integer arithmetic, not carryless binary-field products.

The [existing integer kernels](Concrete-integers.md#quotient-and-remainder)
retain their ABI/order. `integer_divrem64` is2→2; its zero divisor normalizes
to numerator0/divisor1. The old8→8 `integer_divrem256` remains the fixed callee
on the rare completed-next-fault path. Four new bucket definitions receive the
existing fixed `integer_mul32` ID during registration.

Wrapper equations alone do not authenticate private Q/R. Actual callee and
product visits must balance every receipt, including an unused quotient in MOD,
an unused remainder in DIV, or a forged padded result limb. Advice supplies
witness values and cannot replace these relations.

## Definition 5. Zero-divisor fast conformation

`opcode_family_divmod_zero` receives a literal-zero divisor and returns literal0
for every04–07 byte. The numerator is irrelevant and is neither read nor
advanced. It remains available for later reuse/declaration. The only possible
resource interactions are the lower stack slot and next-byte fetch.

This component requires genuine gas/height success and a defined successor,
including EOF STOP. It makes no integer call and has no Q/R advice. Nonzero
actual divisor records cannot match it. Undefined successors use the shared
completed-next-fault component, which also handles d=0.

## Definition 6. Shared failure cases

`opcode_family_divmod_source_fault` accepts exactly gas<5, height<2 or
height>1024 in the admitted carrier domains. It advances clock, preserves
PC/height/paidWords, and emits gas0 at shared dispatch65536. It reads no operand
or code and calls no arithmetic helper.

`opcode_family_divmod_next_fault` requires gas/stack success, reads both full
operands, computes the actual result through `integer_divrem256`, and checks
that the fetched successor is undefined. It writes the completed result and
advances PC/height/clock before emitting gas0/65536. Choice bit0 controls
signedness and bit1 selects remainder, pooling all four source bytes. Its rare
full-width arithmetic cost remains explicit rather than duplicating fault IDs.
Both cases use `shared_fault` and ordinary flag16 halt. Clock/PC cannot wrap.

Witness selection handles source failure, then undefined successor, divisor0,
applicable narrow operands, and finally the true magnitude bucket. Every
chosen component checks its own conditions; no compiler inference is assumed.

## Definition 7. Physical input layout

The ten normal integer components and completed-next-fault use:

| Indices | Field |
|---|---|
|0…7|run,frame,code,clock,PC,gas,height,codeSize|
|8…11|actual next-fetch code word, EVM limbs|
|12…15|numerator, top stack word|
|16…19|divisor, lower stack word|
|20/21/22|prior numerator/divisor/code timestamps|
|23|reserved former next-dispatch guess, unused|
|24|actual hot paidWords|
|25|choice bit1 remainder; bit0 signed only in next-fault|
|26/27, narrow|unsigned magnitude Q/R;28 total inputs|
|26…29/30…33, wide|unsigned magnitude Q4/R4;34 total inputs|

Source-fault has10 inputs: hot0…7,paidWords8,choice9. Zero-divisor has17:
hot0…7,code8…11,prior divisor/code stamps12/13,reserved14,paidWords15,choice16.
Their pooled source byte uses the low two choice bits. No new protocol flags
or hot/resource packet fields are introduced.

## Definition 8. Actual costs

| Component | Wrapper rows | Wrapper terms | Witness words | Complete arithmetic rows | Visits before halt |
|---|---:|---:|---:|---:|---:|
|unsigned bucket1|1346|6487|51|35650|18|
|unsigned bucket2|1282|6423|51|52354|26|
|unsigned bucket3|1218|6359|51|52354|26|
|unsigned bucket4|1154|6295|51|35650|18|
|unsigned64|898|5273|35|7812|6|
|signed bucket1|2112|12604|63|36416|18|
|signed bucket2|2048|12414|63|53120|26|
|signed bucket3|1984|12222|63|53120|26|
|signed bucket4|1920|12030|63|36416|18|
|signed64|1152|6978|39|8066|6|
|completed-next-fault|1896|11824|63|66050|42|
|source-fault|181|858|13|181|1|
|zero-divisor|807|4737|29|807|1|

The thirteen wrappers total17998 rows/104504 terms. STOP/shared fault adds one
zero-row visit. PUSH and declarations are separate. The largest tuple is the
18-word integer receipt; the library's52-word maximum is unchanged. All these
arithmetic components have zero native rows.

| Pure helper | Own rows | Own terms | Witness words |32×32 visits| Complete rows | Complete visits |
|---|---:|---:|---:|---:|---:|---:|
|bucket1|2048|20963|56|16|34304|17|
|bucket2|2688|82917|74|24|51072|25|
|bucket3|2752|83429|75|24|51136|25|
|bucket4|2240|23011|59|16|34496|17|

The recursive product backend reduces the narrow helper to6914 rows/5 visits
and the general helper on next-byte fault to64154 rows/41 visits. Bucket
helpers remain34304–51136 rows/17–25 visits because they call32×32 leaves
directly. Complete bucket opcode costs are35,650–53,120 rows, compared with
the previous unsigned/signed135,713/136,479. Relative to the updated general
helper, buckets save20.3–46.5% of helper rows. This remains a significant
backend efficiency review item. Replacing two general wrappers with eight
bucket wrappers adds six opcode IDs and four pure IDs; narrow/zero/fault IDs
are preserved.

## Definition 9. Concrete executions and refinement boundary

Temporary actual executions accept116 opcode windows/programs and reject48
malformed cases. The accepted traces total1644 visits after the recursive product change, including20 actual
PUSH32→PUSH32→division→STOP/shared-fault programs closing stack histories with
real scratch declarations. They cover every bucket/opcode, signed minima,
positive bounded quotients, zero/narrow cases, EOF, gas/height/timestamp/clock,
canonical source bytes and completed-successor failure.

A further108 accepted standalone registered helper calls cover interval endpoints
and mixed-high-limb invalid intervals. Twelve coordinated bad-advice calls reject
wrapped256-bit products, remainder≥divisor and nonzero results outside the
interval. All accepted calls close their actual product receipts.

Wrong-bucket opcode controls reject even when zero numerator and advice match
the helper's total-zero result. Signed controls cannot use a raw negative
word's high limb as the magnitude bucket. Forged unused padded Q/R limbs reject
by the full receipt. Coordinated private hints and CPU advice reject QD=2²⁵⁶,N=0
and R=D in all four buckets. These executions check actual local matrices and
complete padded message boundaries, with no source tests or example theorems.

For later refinement: a closed owned opcode trace with a valid domain and the
stated integer relations should implement [Definition1](#definition-1-word-semantics),
charge the stated gas, preserve unrelated resources and satisfy the visit bounds.
The four buckets cover every nonzero divisor magnitude; narrow/zero components
are overlapping efficient implementations. Code histories and incoming control
remain owned opcode-window interfaces; root admission is separate. Frontend,
exporter and backend refinement proofs remain deferred until efficiency review.

Source: `DivisionOpcodes.lean`; factory `divisionOpcodeWorkers`; focused exporter
`ZoltraakEVM/ExportDivisionOpcodes.lean`. Pure definitions/advice projection are in
`src/programs/evm/division_buckets.rs`, with minimal module/helper/advice wiring.
Temporary source/cost/witness/boundary artifacts use `/tmp/evm-division-bucket-*`.
