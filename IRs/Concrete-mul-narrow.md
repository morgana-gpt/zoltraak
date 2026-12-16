# Structurally bounded MUL

[Opcode guide](Concrete-opcodes.md) · [Terms and numeric labels](Concrete-opcodes.md#channel-flag-namespace-and-component-id) · [Implementation sources](Concrete.md#opcode-implementation-sources)

This describes the 64-bit operand conformation of EVM MUL (`0x02`) at the concrete
stack/code interface. A component is a fixed matrix and its ports; a visit is
one instance; a family is a collection. The general MUL component and shared
pessimistic MUL component retain their existing definitions.

## Definition 1. Operands and product

MUL has top factor x and lower factor y. The narrow component accepts
0≤x,y<2⁶⁴ and replaces y by
xy<2¹²⁸. The top slot remains x; lowering stack height does not deallocate it.
All stack values are EVM words represented by four 64-bit limbs, low limb first.

`opcode_MUL_0x02_variant_2` receives both factors as `[low64, 0, 0, 0]` and preserves the
top factor in that form. The fixed `integer_mul64_wide` call receives the two
low limbs and returns the full two-limb 128-bit product. Its ordinary receipt
binds both private product limbs. The result expression zero-extends these
128 bits to 256 bits, making the upper two result limbs literal 0.

Canonical resource words establish the operand domain. An owned public stack
record with any nonzero upper operand limb cannot match these receive ports.
The 128-bit product bound establishes the result width. Private upper factor
and product hints are unused and may take arbitrary values; they cannot change
resource messages or the helper receipt. This replaces 512 redundant zero-bit
pins without weakening the accepted owned stack boundary.

The [integer product backend](Concrete-integers.md#integer-product) remains
unchanged: full 64 uses three checked 32×32 products and carry reconstruction.
No carryless field product is substituted for integer multiplication.

## Definition 2. Control and resource transition

Incoming [execution control](Concrete-resources.md#execution-control) is
`[2, 2, run, clock, frame, code, PC, gas, height, codeSize, paidWords]`.
The already dispatched opcode is MUL (`0x02`); PC points immediately after it.
Successful execution requires gas≥5 and 2≤height≤1024, subtracts 5 gas, increments
clock and PC, reduces height by 1, and preserves paidWords.

Namespace 3/frame slots height−1 and height−2 are top and lower factors. Their
prior timestamps must be strictly below clock; the new timestamps equal clock.
Namespace 5/code word floor(PC/32) supplies the actual next opcode byte. At EOF,
STOP 0 is fetched and the unused code port cancels exactly. Otherwise its prior
timestamp must be strictly below clock. Clock and PC cannot wrap.

Gas/height carrier bounds and all existing success guards remain. An undefined
successor cannot close through an ordinary consumer; the unchanged pessimistic
MUL component handles it. Source faults continue to use that shared component.
No component ID, call target, protocol flag or wire packet shape changes.

## Definition 3. Physical inputs and ports

The physical input layout remains 29 scalar words:

|Indices|Field|
|---|---|
|0…7|run,frame,code,clock,PC,gas,height,codeSize|
|8…11|next-fetch code word, EVM limbs|
|12…15|top factor advice; only 12 is used|
|16…19|lower factor advice; only 16 is used|
|20/21/22|prior top/lower/code timestamps|
|23|reserved former next-dispatch guess, unused|
|24|actual hot paidWords|
|25/26|low/high 64-bit limbs of full 128-bit product|
|27/28|unused private high product limbs|

The helper ABI is fixed 2→2. The component retains four resource receive tuples,
four resource send tuples and one pure call receipt. Its largest tuple is the
11-word execution control; no library maximum changes. Only the narrow
component's stack operand tuples and structural result expression change.

## Definition 4. Measured efficiency and execution boundary

The scoped change removes 512 Boolean rows and 512 terms from the narrow wrapper.
Its witness size drops by eight words. The fixed helper remains 6466 rows,
181991 terms and four visits including its three 32×32 products.

|Metric|Before|After|
|---|---:|---:|
|Wrapper Boolean rows|1432|920|
|Wrapper Boolean terms|5620|5108|
|Wrapper witness words|41|33|
|Complete arithmetic rows|7898|7386|
|Complete arithmetic terms|187611|187099|
|Visits before halt|5|5|

STOP adds one zero-row visit. The component adds no native rows. Full-library
catalogue totals are maintained separately; focused costs and boundaries use
`/tmp/evm-mul-narrow-*`.

Actual executions accept 42 cases and reject 23 malformed cases, with 268 visits
across the accepted executions. They check local matrices, all recursive helper
receipts and complete padded control/stack/code boundaries, including maximal factors,
zero factors, random values, EOF, exact gas and maximal stack height. Mutated
public upper factor/result limbs reject. Arbitrary discarded private upper
hints preserve the canonical boundary. Wrong low or high product hints reject
through the full helper receipt even when the claimed stack result is changed
to match the forged hint. Gas/height/timestamp/clock and undefined-successor
failures retain the existing behavior.

Four real PUSH32→PUSH32→MUL→STOP programs close their stack histories with actual
scratch declarations; the incoming hot token and code histories remain explicit
owned opcode-window boundaries. These executions do not claim root message
admission. Refinement of frontend/export/backend composition remains deferred;
this change introduces no source tests or proof/example theorems.

Source: `ZoltraakEVM/ZkEvm/Circuit/Integers.lean`; existing factory
`integerComponents`; focused exporter `ZoltraakEVM/ExportMulNarrow.lean`.
The exporter emits all three MUL definitions. Before/after comparison confirms
the general and pessimistic definitions are byte-identical; the narrow fixed
call and physical arity also remain unchanged.

The common three-body factory is `multiplicationOpcodeComponents`; the full
`integerComponents` appends it after the unchanged calldata/library prefix.
The focused exporter calls that factory directly, avoiding construction of
unrelated components before filtering. Its fresh three definitions match the
pre-refactor export exactly. This affects export work, not the component
matrices, registration order or resource/receipt ABI.
