Alternating ping-pong with execution-only WG1 records

program/src/lib.rs defines a launcher and two workers. A and B exchange N
packets of M u64 words in each direction. Each request depends on the preceding
reply; A returns its last received packet. N and M are build/WGC parameters
from PING_PONG_N and PING_PONG_M, defaulting to 2 and 2.

The workers call ordinary stateful advice to publish packets and subscribe
to replies. The program holds an early packet or a waiting destination.
Each worker records N one-word ChannelRef keys. State owns the 2N packets,
which WG1 and WG2 borrow through packet::resolve. The root
records 2N channel IDs and the final M-word result. Including inputs, the
three WG1 frames hold 4M + 8N words.

The first send reads the seed. Subsequent sends use the preceding key and a
mask to write the transformed words directly into the destination slot.
WG2 resolves the same keys and independently applies the affine step.

The workers separately declare left and right permutation tuples. WG2
computes the prefix, domain, channel ID and payload from the declared
expressions. It owns per-component blocks with static tuple boundaries.

    result.images.permutation[side][component].tuple(instance, slot)

The example checks record and image consistency. It does not constrain
channel ID uniqueness, so it does not establish authenticated routing.

    cargo xtask codegen ping_pong
    cargo run --release --locked --manifest-path examples/ping_pong/Cargo.toml
    cargo test --locked --manifest-path examples/ping_pong/Cargo.toml
    cargo test --locked --manifest-path examples/ping_pong/Cargo.toml --features no-alloc -- --test-threads=1

The main executable is glue. harness.rs receives native/generated functions
and input values; it does not name program state. program/src/reference.rs
retains identical inputs, stateful advice and outputs. The harness
validates native equality and permutation balance for normal, zero and all-ones
seeds. Tests also compare every image with the independent V-spark evaluator,
exercise ten instances on 1/8 workers, and check independence from WG1 storage.
The process-wide no-alloc guard checks WG2 after allocation, using serial tests.

    PING_PONG_N=16 PING_PONG_M=4 cargo xtask codegen ping_pong
    PING_PONG_N=16 PING_PONG_M=4 cargo run --release --locked --manifest-path examples/ping_pong/Cargo.toml

N and M must match during generation and execution. WG2 is outside the paired
native/WG1 timing. Each timed call creates and drops fresh state and records.
The optional first argument selects WG2 validation threads. CSV output has ten
paired measured batches following four warmups, in nanoseconds per trace.

    python3 examples/ping_pong/sweep.py execution-only
    python3 examples/ping_pong/model.py execution-only

The sweep uses nine training shapes and six holdouts, three launches per shape
on CPU 2. It checks 2N+4 tasklets and the WG1 record sizes.
It restores default generated crates. Data and binaries live under
.local/ping-pong/execution-only/. Previous frame-backed measurements describe
an earlier record layout and should not be compared as identical workloads.

The older A -> B -> C regression remains in examples/delegated_exchange.
