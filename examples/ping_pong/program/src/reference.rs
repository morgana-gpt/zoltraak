//! Native calculation retaining exactly the same component inputs and advice.
//! Registry IDs are supplied by the executable, not guessed by this program.
use crate::{M, N};
use rcs::dsl::build::{Frozen, Instance};
pub fn generate<const ROOT: usize, const A: usize, const B: usize>(
    seed: [u64; M],
) -> (Frozen<crate::State>, [u64; M]) {
    let ids: [u64; 2 * N] = std::array::from_fn(|i| i as u64);
    let input: [u64; M + 2 * N] = std::array::from_fn(|i| if i < M { seed[i] } else { ids[i - M] });
    let mut packets = [[0; M]; 2 * N];
    let mut packet = seed;
    for i in 0..N {
        for j in 0..M {
            let request = packet[j].rotate_left(1) ^ (i as u64 + 1);
            let reply = request.rotate_left(1) ^ !(i as u64 + 1);
            packets[i][j] = request;
            packets[N + i][j] = reply;
            packet[j] = reply;
        }
    }
    let root_advice: [u64; 2 * N + M] =
        std::array::from_fn(|i| if i < 2 * N { ids[i] } else { packet[i - 2 * N] });
    (
        Frozen::new(
            crate::State::native(packets.into_iter()),
            vec![
                Instance::new(ROOT, &seed, &root_advice),
                Instance::new(A, &input, &ids[N..]),
                Instance::new(B, &input, &ids[..N]),
            ],
        ),
        packet,
    )
}
