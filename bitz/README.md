# Integer multiplication with BitZ

Each power-of-two block packs 16 u64 lanes in lane-major order. The
little-endian operands each occupy four lanes. The next eight lanes are
their full 512-bit product. For 2^b instances, the low k coordinates
are six bit positions and k-6 instance coordinates. The remaining
instance coordinates and four lane coordinates index the columns.
There are exactly 1024 bits per instance.

A post-commitment seed and b determine a fresh (128-k)-bit prime.
Spartan's outer sumcheck checks the multiplication residual at a random
equality weight. A further challenge batches the three terminal openings.
Their coefficients factor into row and column vectors, so only one BitZ
reduction is needed. Integer row sums are strictly below 2^128-1.
A false integer equation can survive if the prime divides its nonzero
difference, in addition to the errors of the field protocols. The
returned binary query must be authenticated by the caller.

## Isolated performance

Run in this directory with a free logical CPU (here CPU 1).

```sh
RUSTFLAGS='-C target-cpu=native' cargo build --locked --release --example parity
RAYON_NUM_THREADS=1 taskset -c 1 target/release/examples/parity 20 12 5
RAYON_NUM_THREADS=1 taskset -c 1 target/release/examples/parity 22 14 5
```

Reference is worldfnd/BitZ 266d87fa36328be31482acafd64a14dde6c862d4.
Both timers cover the integer column fold and product GKR up to the
binary inner product. Input construction, correctness checks, application
zerocheck and PCS are outside the timers. One warmup initializes the
native reusable workspace and fixed-base tables. Runs alternate order.
The CSV fields are bit and row logarithms, Rayon threads, trial,
reference and native prover milliseconds, then reference and native
milliseconds for 131072 scalar multiplications across eight lanes.
The field adjustment multiplies reference time by native/reference
multiplication time. The portable GHASH path on this x86 machine is
particularly slow. These ratios are specific to this machine and build.

Five-run medians on AMD EPYC 7443P in milliseconds

| log bits | upstream | adjusted per trial | native |
|---|---|---|---|
| 20 | 4053.34 | 12.81 | 11.61 |
| 22 | 16229.83 | 51.95 | 45.04 |

## RCS use and scope

The default build enables the `bitz` feature. Use
`rcs::programs::mul256::callable(id)` once in the program. The incoming
tuple contains the two ordinary call words (zero and component ID),
then the 16 witness words in the order above. For example, to prove a
single public multiplication set the entry and ID to zero and provide
the 16 limbs as the public input. Use the ordinary frame packer and
execution proof API. Verifier-only builds can select
`--no-default-features --features bitz`. A build without BitZ rejects
programs requiring it.

All calls share one power-of-two domain. The RCS backend requires two complete,
independently seeded reductions after the WHIR commitment and out-of-domain
sampling. Both seeds are drawn before either subproof. Both binary queries are
authenticated in the shared opening. The verifier fixes two checks; it does not
accept a proof-selected count. Its native marker is `Mul256-2check-v1`, rejecting
older one-check RCS proofs. The individual BitZ subproof remains v2.

A single random-prime reduction has an extra bad-prime and prime-field protocol
error and does not inherit a125-bit claim from the binary backend. The actual
shape gives104–122-bit primes. See the explicit
[soundness accounting](../IRs/Concrete-bitz-soundness.md), including prime sampling,
two complete reductions and the still-additive common opening/PCS budget.
The squared repetition bound there is interactive/private-randomness only. Two
independent Fiat–Shamir subproofs do not automatically multiply concrete grinding
work; prime-field sumcheck grinding is not implemented here, and concrete125-bit
ROM security of the native relation remains unestablished.

A 1,023-call batch proves one 1,024-instance statement with one zero instance,
using both complete reductions.
Only live instances enter the commitment. The verifier restricts the
terminal evaluation to its compact storage tiles by fixing high instance
coordinates. Each tile receives the corresponding equality weight and
the absent suffix contributes zero. Independent mixing challenges batch both terminal evaluations into the existing
shared WHIR opening.

The v2 multiplication transcript uses column order [lane, high instance]
so whole inactive groups form a suffix. One group spans 2^(k-6)
instances. Its 16 columns fill a word of LUT nibbles. For a fully padded
column all GKR nodes equal one, including after any row bindings.
The prover omits these columns from the integer fold, LUT scans,
scratch arrays, vector products and row sumcheck folds. Summing the
missing column equality weights restores the constant contribution.
The slope term vanishes. Before binding the column coordinates the
prover restores the constant suffix on two short vectors. The last
partly filled group, bit transpose, prime sumcheck and final column
rounds still see padding. Tests compare the complete transcript with a
dense run. Historical Mul256 proofs require the earlier verifier.

The upstream dynamic prime field uses process-global metadata.
Prime-field operations are serialized across concurrent proofs, with
a dedicated Rayon pool for the upstream parallel kernels. Applications
must avoid changing the same upstream dynamic modulus independently.
The binary prover runs outside that lock. Recursive circuit verification
of Mul256 is unsupported and rejected. This port targets little-endian
machines and has not undergone an independent cryptographic audit.
