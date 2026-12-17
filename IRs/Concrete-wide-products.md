# Bounded full products in private native-frame RAM

This family computes a full product of two integers of 1…32 digits, with radix B=2²⁵⁶.
If aᵢ and bⱼ are the source digits, its intended contract is
X=ΣᵢaᵢBⁱ, Y=ΣⱼbⱼBʲ and XY=ΣₖpₖBᵏ with 2n output digits. The inputs may therefore
have up to 8192 bits; the output retains the entire product.
The family is a reusable part of MODEXP's forthcoming modular engine, not a
complete MODEXP implementation. Its refinement theorem is not formalized yet.

## Definition 1. Workspace and one-shot request

A caller owns a native frame's namespace 0 RAM with a genuine declaration bound
covering every used index. A 512-word bound suffices for every allowed request.
Eight disjoint banks have 64 words each. Bank IDs are 0…7;
digit i of bank b is RAM index 64b+i. Each digit is a full EVM Word256, with four
low-limb-first u64 carriers. Source digits are little-digit-first: index i has
weight Bⁱ. Both source banks use their first n words; the output bank uses 2n.
The output bank differs from both source banks. Prior output values may be
arbitrary, and every actual old value/timestamp is authenticated before overwrite.

The family owns every possible emitted value on private flags 123–125:

|Packet|Complete tuple|
|---|---|
|Request|`[123,run,frame,startClock,n,bankA,bankB,bankOut]`|
|Completion|`[125,run,frame,startClock,n,bankA,bankB,bankOut,endClock]`|

The request domain excludes n=0 and requires 1≤n≤32. Run/frame/startClock remain
full 64-bit values. The completion binds every bank/width field and startClock,
so callers cannot interchange results of differently parameterized calls merely
because they reuse a clock. Each actual memory visit requires its previous
timestamp to precede the current clock; clock increments reject wrap.

This private scratch capacity does not change EVM paid-memory extent or charge
ordinary memory-expansion gas: a native frame has no ordinary opcode steps
while its native continuation is suspended. CALL/root launch already supplies
its RAM declaration bound. An insufficient bound cannot close the real RAM
histories. The original native input view is external to this workspace; MODEXP admission
requires a different owner for nonempty namespace 0 input, while namespace 2 is
already distinct. No extra owner
allocator, resource namespace or standalone read/write component is introduced.

## Definition 2. Packed 14-word cursor

The hot cursor is exactly
`[124,run,frame,startClock,currentClock,accLow4,accMiddle4,packed]`.
The first four scalar IDs/clocks remain 64-bit. The accumulator has 518 live bits:
low 256, middle 256 and six high bits. The remaining metadata is packed by fixed
wiring into the same word as those six high bits:

|Packed bits|Meaning|
|---|---|
|0…5|Accumulator bits 512…517|
|6…11|n|
|12…17|Output column|
|18…23|Next term index|
|24…29|Final term index|
|30…32|Source bankA|
|33…35|Source bankB|
|36…38|Output bank|
|39…63|Canonical zero|

Final-term indices are ≤31; the next-term sentinel may be 32. Canonical receive
ports bind these widths without pinning discarded private input bits. Public
packets with noncanonical high bits cannot match those ports. The per-column
finish reconstructs nextTerm=end+1 in its receive, preventing early retirement.

## Definition 3. Product visits and carry discipline

For distinct banks, column k visits all pairs i+j=k with 0≤i,j<n. One visit reads
the actual two digits, consumes their real fixed 8→8 native full-product receipt,
and adds all 512 product bits to the 518-bit accumulator. Its 519-bit sum must have
zero overflow bit. Narrow counters advance each term once. At column completion
the low 256 bits become pₖ, and the accumulator shifts right by 256 for the next
column. The final column receives a structurally zero upper carry before
emitting the completion. Thus carries cannot silently disappear at either a
512-bit partial product or the terminal boundary.

For the same bank, the input is a square. The column range uses i≤j. Offdiagonal
visits add 2aᵢaⱼ and retain the 513th bit; diagonal visits read the one actual word
once and use it for both native factors. This avoids duplicate memory histories
and saves almost half the native products. The honest accumulator is in fact
less than 2⁵¹⁷: incoming carry is less than 32B and at most 32 products are each
below (B−1)². The 518-bit carrier is a conservative implementation bound.

There are no unrooted cursor cycles: terms strictly increase through a bounded
interval, column completion strictly increases k, and the final component emits
no cursor on flag 124. Equivalently the remaining-column/remaining-term rank decreases.
The begin component seeds the only initial zero accumulator and validates bank
separation and the nonempty width domain.

## Definition 4. Components, physical inputs and measured cost

`wideProductComponents` constructs only these six components. The focused
exporter calls it directly, without constructing the entire EVM catalogue.
The begin component takes seven input words: the request payload. Each term
component takes 31 input words: thirteen cursor payload words at indices 0…12,
the two four-word source digits at 13…20, their timestamps at 21…22, and eight
native result hints at 23…30. The diagonal component ignores the second source
digit hints and uses the first source digit twice. Column and final-column
components take eighteen input words: thirteen cursor payload words, the old
four-word output digit at 13…16, and its timestamp at 17.

|Component|Boolean rows|Native products per visit|
|---|---:|---:|
|Begin|78|0|
|Distinct-bank term|732|1|
|Square offdiagonal|735|1|
|Square diagonal|659|1|
|Column completion|183|0|
|Final column|137|0|

The six definitions total 2524 rows and 14588 terms. A complete distinct product
has 732n²+366n+32 Boolean rows, n² native products and 2n²+2n+1 total visits.
A square has 735n(n−1)/2+1025n+32 Boolean rows, n(n+1)/2 native products and
n(n+1)+2n+1 visits. At n=32 these are 761312 rows/1024 products/2113 visits,
versus 397392 rows/528 products/1121 visits for a square. Native proof cost is
additional; zero Boolean multiplication rows in the native relation does not
make those products free. The largest new packet is the 18-word native receipt;
the hot cursor has 14 words and the existing global 52-word limit suffices.

This is the explicit bounded schoolbook fallback. Large-width Karatsuba or other
reviewed multiplication algorithms may improve the asymptotic cost; this family
does not claim that optimization. No Boolean bigint multiplication is generated.

## Definition 5. Actual witness API and boundary

`wide_products::execute` / `execute_json` take `ProductJob` with run/frame/clock,
digits, three bank IDs and current frame-RAM words. Each native result hint is
obtained by one actual callee execution. `run_with` reuses exactly those frames
when target, arguments and result arity match; it does not compute or insert the
native witness twice. All local matrices and the complete padded permutation
boundary are checked. The report returns the real request/completion, output
digits, touched initial/final RAM endpoints and visit counts. No host integer
multiplication is an acceptance oracle.

Actual matrix executions cover widths 1,2,3,4,7,16,32, each with zero/maximal/random
factors as both distinct products and squares, plus full-width run/frame IDs and
endClock=2⁶⁴−1. All 43 cases close;11 malformed cases reject, including overflow
of 518 bits, false native-result hints, early column retirement, nonzero terminal
carry, public packed high bits and changed source/output/completion records.
There are 13253 actual visits and 6214 native products across that suite.

Two further prefixes use the existing real immutable→RAM copy engine, then this
product family, then genuine batched scratch declarations and the RAM anchor.
All native receipts and frame-RAM histories close internally, with independent
expected product digits supplied at declaration. They cover n=2 distinct and
n=3 square in 56 visits. Their remaining interface explicitly contains owned copy
requests/completions, the product request/completion, one RAM declaration demand,
and the immutable input endpoints; this is not an admitted EVM/root-message claim.
Source exports, costs, actual frames and reports remain on disk under
`.local/bitz/wide-product/`. No source tests or proof-theorem campaign are added.

MODEXP's actual source normalization, quotient/remainder reduction with full
reconstruction and r<m, exponent loop, final mLen-byte encoding and child/root
retirement remain subsequent work. The native-product Fiat–Shamir security scope
is recorded separately in [the soundness note](Concrete-bitz-soundness.md).
