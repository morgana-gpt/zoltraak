# Integer division and remainder opcode components

[Opcode guide](Concrete-opcodes.md) · [Terms and numeric labels](Concrete-opcodes.md#channel-flag-namespace-and-component-id) · [Implementation sources](Concrete.md#opcode-implementation-sources)

The active product dependency is the
[native full-product backend](Concrete-mul256-native.md#definition-4-scalar-arithmetic-linking).
The opcode semantics and helper interfaces below are retained. Historical cost
comparisons precede the current padding/compiler pass; use the
[current catalogue](Concrete-costs.csv) for component rows and the native-backend
reference for complete helper/native call counts.

DIV (`0x04`), SDIV (`0x05`), MOD (`0x06`) and SMOD (`0x07`) consume two stack
words, return a quotient or remainder, and charge 5 gas. This family has
thirteen opcode components and four divisor-bucket helpers. Its conformations
select unsigned/signed operands, narrow values, divisor width, zero divisors,
and shared failure cases.

The opcode bodies use inline stack/code ports and fixed pure-helper calls.
The [integer kernels](Concrete-integers.md) supply checked quotient/remainder
and product relations. The sections below define the exact results first,
then the conformations, helper contracts, layouts and costs.

## Definition 1. Word semantics

A word is a value in [0,2²⁵⁶), represented by four 64-bit limbs, low limb first.
Its signed interpretation s(x) is x below 2²⁵⁵ and x−2²⁵⁶ otherwise. Results are
encoded modulo 2²⁵⁶. The numerator n is the top stack word; divisor d is directly
below it. This operand order matches the EVM.

For d=0, all four operations return 0. For d≠0, DIV returns floor(n/d), and MOD
returns n mod d. For signed operations, let a=|s(n)|, b=|s(d)| and
(q,r)=(floor(a/b),a mod b). SDIV restores the quotient sign; SMOD restores only
the numerator's sign. Signed division therefore truncates toward 0.
The magnitude 2²⁵⁵ is unsigned: SDIV(−2²⁵⁵, −1) encodes the EVM word 2²⁵⁵.
Negative sign restoration preserves a zero magnitude as 0.

## Definition 2. Control and successful step

Incoming [execution control](Concrete-resources.md#execution-control) is
`[2, opcode, run, clock, frame, code, PC, gas, height, codeSize, paidWords]`.
PC points immediately after the dispatched opcode. A successful binary step
requires gas≥5 and 2≤height≤1024, subtracts 5 gas, increments clock and PC, and
reduces height by 1. Paid memory is preserved. The 32-bit gas and 11-bit stack height are canonical
computed values at the receive port; unused private high bits are pruned.

Namespace 3/frame slots height−1 and height−2 contain n and d. Ordinary integer
components preserve n and replace d with the result, advancing both histories
to the incoming clock. The popped numerator slot is not deallocated.
Namespace 5/code word floor(PC/32) supplies the actual next opcode byte. Active
reads require prior timestamps strictly below clock. Outside code the byte is
STOP 0 and the unused code port cancels exactly.

Successful components emit the actual fetched byte. An undefined byte has no
ordinary consumer, so cannot close an optimistic execution. The shared
[completed-next-fault component](#definition-6-shared-failure-cases) implements
that case. Control carries no guessed ID or conformation byte.

## Definition 3. Checked divisor buckets and narrow operands

For an unsigned nonzero divisor magnitude D, bucket k means its highest nonzero
64-bit limb is k−1: 2⁶⁴⁽ᵏ⁻¹⁾ ≤ D <2⁶⁴ᵏ, where 1≤k≤4. For signed operations D is
|s(d)|, never the raw negative word. Every nonzero magnitude has exactly one
bucket.

`opcode_family_DIV_0x04__MOD_0x06_unsigned_bucket_k` and
`opcode_family_SDIV_0x05__SMOD_0x07_signed_bucket_k` explicitly check that magnitude limb k−1
is nonzero and all higher magnitude limbs are zero. Each physical component
calls only its fixed `integer_divrem256_bucket_k`. Its private four-limb quotient/remainder magnitude
hints are bound to the complete receipt. The interval check is necessary even
for n=0 because the total helper returns 0 outside its bucket, as specified in
[Definition 4](#definition-4-pure-integer-contracts).

`opcode_family_DIV_0x04__MOD_0x06_unsigned_64` requires actual zero-extended unsigned 64-bit
stack operands. `opcode_family_SDIV_0x05__SMOD_0x07_signed_64` requires actual sign-extended
signed 64-bit operands. Complete canonical resource words enforce these domains,
avoiding 384 upper-bit pin rows. These components call `integer_divrem64` on
unsigned magnitudes; irrelevant private upper limbs are pruned.

Narrow signed restoration never sign-extends a 64-bit magnitude. It conditionally
negates the low 64 bits and fills the upper 192 bits only for a required negative
nonzero result. SDIV(−2⁶³, −1) therefore produces positive 2⁶³. Wide bucket results
likewise structurally zero-pad unused magnitude limbs before 256-bit restoration.
Thus SDIV(−2²⁵⁵,−2¹⁹²) produces positive 2⁶³ despite its one-limb quotient.

Each sign/domain component handles both quotient and remainder. Let r be its
checked quotient/remainder selector (0 for quotient, 1 for remainder), and s
its fixed signedness bit. The source byte is 4 + 2r + s: only 0x04/0x06 for
unsigned operations or 0x05/0x07 for signed operations. Other private selector
bits do not change that byte. Ten optimistic components cover two narrow domains
and eight sign/bucket cases.

## Definition 4. Pure integer contracts

`integer_divrem256_bucket_k` takes eight 64-bit words encoding four-limb N and D, and returns eight
words encoding four-limb Q and R. It returns ordinary Euclidean division inside its
[checked interval](#definition-3-checked-divisor-buckets-and-narrow-operands),
and (Q,R)=(0,0) outside it. Ordinary opcode callers must guard the true bucket;
a correct total helper alone does not establish ordinary division.

The relation computes interval validity from D. Invalid inputs normalize to
N=0,D=1. CPU advice supplies five words: 5−k quotient limbs and k remainder
limbs. The output structurally pads the unused limbs with literal 0.
The CPU recipe reuses existing 256-bit divrem advice and projects the five active
words; it does not determine acceptance. Known base advice dispatch precedes the
bucket advice, so obtaining base advice cannot recursively reenter fallback.

N<2²⁵⁶ and D≥2⁶⁴⁽ᵏ⁻¹⁾ imply Q<2⁶⁴⁽⁵⁻ᵏ⁾, and R<D fits k limbs. The
rectangular (5−k)×k 64-bit product uses 16/24/24/16 actual 32×32 product calls.
Products and carries are inlined into each helper. There is no additional
product helper ID or witness-selected pure target.

The relation checks QD+R=N across all 320 bits, with the high 64 numerator bits
zero, and separately checks R<D. Structural operand widths alone imply no
320-bit overflow: with a=64(5−k), b=64k,
(2ᵃ−1)(2ᵇ−1)+(2ᵇ−1)=2³²⁰−2ᵃ <2³²⁰. No discarded carry can conceal a false
reconstruction. These equations force Q=R=0 for normalized invalid inputs.
They use Boolean integer arithmetic, not carryless binary-field products.

The [existing integer kernels](Concrete-integers.md#quotient-and-remainder)
retain their ABI/order. `integer_divrem64` is 2→2; its zero divisor normalizes
to numerator 0/divisor 1. The old 8→8 `integer_divrem256` remains the fixed callee
on the rare completed-next-fault path. Four new bucket definitions receive the
existing fixed `integer_mul32` ID during registration.

Wrapper equations alone do not authenticate private Q/R. Actual callee and
product visits must balance every receipt, including an unused quotient in MOD,
an unused remainder in DIV, or a forged padded result limb. Advice supplies
witness values and cannot replace these relations.

## Definition 5. Zero-divisor fast conformation

`opcode_family_DIV_0x04__SDIV_0x05__MOD_0x06__SMOD_0x07_zero` receives a literal-zero divisor and returns literal 0
for every 04–07 byte. The numerator is irrelevant and is neither read nor
advanced. It remains available for later reuse/declaration. The only possible
resource interactions are the lower stack slot and next-byte fetch.

This component requires genuine gas/height success and a defined successor,
including EOF STOP. It makes no integer call and has no Q/R advice. Nonzero
actual divisor records cannot match it. Undefined successors use the shared
completed-next-fault component, which also handles d=0.

## Definition 6. Shared failure cases

`opcode_family_DIV_0x04__SDIV_0x05__MOD_0x06__SMOD_0x07_source_fault` accepts exactly gas<5, height<2 or
height>1024 in the admitted carrier domains. It advances clock, preserves
PC/height/paidWords, and emits gas 0 at shared dispatch 65536. It reads no operand
or code and calls no arithmetic helper.

`opcode_family_DIV_0x04__SDIV_0x05__MOD_0x06__SMOD_0x07_next_fault` requires gas/stack success, reads both full
operands, computes the actual result through `integer_divrem256`, and checks
that the fetched successor is undefined. It writes the completed result and
advances PC/height/clock before emitting gas 0/65536. Choice bit 0 controls
signedness and bit 1 selects remainder, pooling all four source bytes. Its rare
full-width arithmetic cost remains explicit rather than duplicating fault IDs.
Both cases use `shared_fault` and ordinary channel flag 16 halt. Clock/PC cannot wrap.

Witness selection handles source failure, then undefined successor, divisor 0,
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
|25|choice bit 1 remainder; bit 0 signed only in next-fault|
|26/27, narrow|unsigned magnitude Q/R;28 total inputs|
|26…29/30…33, wide|unsigned magnitude Q 4/R 4;34 total inputs|

Source-fault has 10 inputs: hot 0…7,paidWords 8,choice 9. Zero-divisor has 17:
hot 0…7,code 8…11,prior divisor/code stamps 12/13,reserved 14,paidWords 15,choice 16.
Their pooled source byte uses the low two choice bits. No new protocol flags
or hot/resource packet fields are introduced.

## Definition 8. Actual costs

| Component | Wrapper rows | Wrapper terms | Witness words | Complete arithmetic rows | Visits before halt |
|---|---:|---:|---:|---:|---:|
|unsigned bucket 1|1346|6487|51|35650|18|
|unsigned bucket 2|1282|6423|51|52354|26|
|unsigned bucket 3|1218|6359|51|52354|26|
|unsigned bucket 4|1154|6295|51|35650|18|
|unsigned 64|898|5273|35|7812|6|
|signed bucket 1|2112|12604|63|36416|18|
|signed bucket 2|2048|12414|63|53120|26|
|signed bucket 3|1984|12222|63|53120|26|
|signed bucket 4|1920|12030|63|36416|18|
|signed 64|1152|6978|39|8066|6|
|completed-next-fault|1896|11824|63|66050|42|
|source-fault|181|858|13|181|1|
|zero-divisor|807|4737|29|807|1|

The thirteen wrappers total 17998 rows/104504 terms. STOP/shared fault adds one
zero-row visit. PUSH and declarations are separate. The largest tuple is the
18-word integer receipt; the library's 52-word maximum is unchanged. All these
arithmetic components have zero native rows.

| Pure helper | Own rows | Own terms | Witness words |32×32 visits| Complete rows | Complete visits |
|---|---:|---:|---:|---:|---:|---:|
|bucket 1|2048|20963|56|16|34304|17|
|bucket 2|2688|82917|74|24|51072|25|
|bucket 3|2752|83429|75|24|51136|25|
|bucket 4|2240|23011|59|16|34496|17|

The recursive product backend reduces the narrow helper to 6914 rows/5 visits
and the general helper on next-byte fault to 64154 rows/41 visits. Bucket
helpers remain 34304–51136 rows/17–25 visits because they call 32×32 leaves
directly. Complete bucket opcode costs are 35,650–53,120 rows, compared with
the previous unsigned/signed 135,713/136,479. Relative to the updated general
helper, buckets save 20.3–46.5% of helper rows. This remains a significant
backend efficiency review item. Replacing two general wrappers with eight
bucket wrappers adds six opcode IDs and four pure IDs; narrow/zero/fault IDs
are preserved.

## Definition 9. Refinement boundary

The intended theorem is: a balanced owned opcode execution with valid incoming
control, stack/code histories and the stated helper contracts implements the
[word semantics](#definition-1-word-semantics), charges 5 gas, preserves unrelated
resources and satisfies the visit bounds above. The four buckets cover every
nonzero divisor magnitude. Narrow and zero-divisor conformations provide
additional implementations of the same results.

Actual helper visits must close every call receipt. This includes unused
quotient/remainder limbs and structurally padded limbs; private advice alone
does not authenticate a result. The helper relation must reject a reconstructed
product that wraps, a remainder at least as large as its divisor, or a nonzero
result outside a bucket's admitted interval.

The executable bodies and witness recipes are implemented. General opcode,
exporter and backend refinements remain deferred until efficiency review.
The [library audit](Concrete-library-audit.md) records the implementation
milestone; the [cost catalogue](Concrete-costs.csv) records current matrices.
