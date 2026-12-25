use evm::{Coordinator, hints};
use rcs::dsl::build::{BuiltProgram, Program, U, custom::keccak};
use sha3::{Digest, Keccak256};

fn program() -> BuiltProgram {
    let p = program::Target::build();
    p.install_extraction(&affine_kernels::extract().unwrap())
        .unwrap();
    p
}

fn digest(bytes: &[u8]) -> [u64; 4] {
    let result = Keccak256::digest(bytes);
    std::array::from_fn(|i| u64::from_be_bytes(result[24 - 8 * i..32 - 8 * i].try_into().unwrap()))
}

fn limbs(bytes: &[u8]) -> Vec<u64> {
    bytes
        .chunks(8)
        .map(|buf| {
            let mut word = [0; 8];
            word[..buf.len()].copy_from_slice(buf);
            u64::from_le_bytes(word)
        })
        .collect()
}

fn memory(bytes: &[u8], offset: usize) -> (Coordinator, Vec<u64>) {
    let mut s = Coordinator::default();
    hints::begin(&mut s, U::from_words([1]));
    hints::open_frame(
        &mut s,
        1 << 40,
        U::from_words([0; 3]),
        U::from_words([0; 3]),
        U::from_words([0; 4]),
        U::from_words([0; 2]),
    );
    let size = (offset + bytes.len()).div_ceil(32);
    let mut ram = vec![0xa5; size * 32];
    ram[offset..offset + bytes.len()].copy_from_slice(bytes);
    for (i, w) in ram.chunks_exact(32).enumerate() {
        hints::write_scratch(
            &mut s,
            (1 << 21) | i as u32,
            U::from_words([1]),
            U::from_words(limbs(w).try_into().unwrap()),
        );
    }
    (
        s,
        vec![
            (1 << 40) | 2,
            0,
            (size as u64) << 43,
            0,
            offset as u64,
            bytes.len() as u64,
        ],
    )
}

fn write(records: &[witness::Instance]) -> writer::Witness {
    writer::write(writer::allocate(
        records,
        1,
        &writer::BalancedStaticScheduler,
    ))
}

fn valid(p: &BuiltProgram, w: &writer::Witness) -> bool {
    p.components
        .iter()
        .zip(&w.components)
        .enumerate()
        .all(|(id, (c, r))| {
            id == witness::component_index(witness::id!(keccak))
                || (0..r.count).all(|i| {
                    let start = r.base.witness + i * r.stride.witness;
                    c.satisfies(&w.images.witness[start..][..r.stride.witness])
                })
        })
}

#[test]
fn exact_rate_and_unaligned_memory() {
    let p = program();
    for n in [0, 1, 31, 32, 33, 135, 136, 137, 272] {
        let mut bytes: Vec<u8> = (0..n).map(|i| (13 + 71 * i) as u8).collect();
        if n > 1 {
            bytes[n - 1] = 0;
        }
        let mut args = vec![n as u64];
        args.extend(limbs(&bytes));
        args.resize(37, 0);
        let (records, out) = witness::wg1_at::<4>(
            &mut Coordinator::default(),
            witness::id!(program::advised),
            &args,
        );
        assert_eq!(out, digest(&bytes), "advice n={n}");
        let w = write(&records);
        assert!(valid(&p, &w));
        let k = witness::component_index(witness::id!(keccak));
        assert_eq!(w.components[k].count, n / 136 + 1);
        for offset in [0, 1, 31] {
            let (mut state, args) = memory(&bytes, offset);
            let (records, out) =
                witness::wg1_at::<4>(&mut state, witness::id!(program::ram), &args);
            assert_eq!(out, digest(&bytes), "memory n={n}, offset={offset}");
            let w = write(&records);
            assert_eq!(w.components[k].count, n / 136 + 1);
            assert!(valid(&p, &w));
        }
    }
}
