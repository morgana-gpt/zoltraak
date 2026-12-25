mod bls;
#[path = "../../common/evm.rs"]
mod checks;
mod curves;
mod modexp;
mod pairing;

use evm::{Coordinator, Precompile};
use program::{GUARD, OFFSET, START, WORDS};
use rcs::{Statement, dsl::build::BuiltProgram};

fn limbs(data: &[u8]) -> impl Iterator<Item = u64> + '_ {
    let (words, extra) = data.as_chunks::<8>();
    assert!(extra.is_empty());
    words.iter().map(|v| u64::from_le_bytes(*v))
}

fn execute(
    p: &BuiltProgram,
    which: Precompile,
    data: &[u8],
    gas: u64,
    window: usize,
    expected: Option<(u64, &[u8])>,
) -> (writer::Witness, Statement) {
    let mut ram = [0xdd; 32 * WORDS];
    ram[START..][..data.len()].copy_from_slice(data);
    let mut input = vec![which as u64, gas, data.len() as u64, window as u64];
    input.extend(limbs(&ram));
    let (rows, []) = witness::wg1(
        &mut Coordinator::default(),
        input.as_slice().try_into().unwrap(),
    );
    let w = checks::write(&rows, 2);
    input.insert(0, 0x1100);

    let mut output = [GUARD as u8; 32 * WORDS];
    let (remaining, bytes) = expected.unwrap_or((0, &[]));
    let n = bytes.len().min(window);
    output[OFFSET..][..n].copy_from_slice(&bytes[..n]);
    let mut response = vec![
        0x1101,
        remaining,
        expected.is_some() as u64,
        0,
        0,
        0,
        bytes.len() as u64,
        0,
        0,
        0,
    ];
    response.extend(limbs(&output));
    let st = Statement {
        counts: w.components.iter().map(|c| c.count as u32).collect(),
        left: vec![input, response],
        right: vec![],
        log_inv_rate: 1,
    };
    assert!(
        checks::balanced(p, &w, st.left.clone(), vec![]),
        "{which:?} len {} gas {gas} window {window}",
        data.len()
    );
    (w, st)
}

fn data(n: usize) -> Vec<u8> {
    (0..n).map(|i| (i * 37 + 3) as u8).collect()
}

#[test]
fn identity_preserves_the_full_length_and_copies_only_the_requested_prefix() {
    checks::generated(|| {
        let p = checks::build();
        for n in [0, 1, 27, 28, 31, 32, 33, 63, 64, 129, 233] {
            let input = data(n);
            let fee = 15 + 3 * n.div_ceil(32) as u64;
            for (gas, window) in [
                (fee, 241),
                (fee + 7, 17),
                (fee, 0),
                (fee - 1, 231),
                (14, 32),
            ] {
                let expected = gas.checked_sub(fee).map(|rest| (rest, input.as_slice()));
                execute(&p, Precompile::Identity, &input, gas, window, expected);
            }
        }
    });
}

#[cfg(feature = "proof")]
fn prove(p: &BuiltProgram, w: writer::Witness, mut st: Statement) {
    use rcs::{
        Verifier,
        verifier::{Profile, pack_wg2},
    };
    let key = Verifier::vspark(p, Profile::default()).unwrap();
    let (h, words) = pack_wg2(key.program(), &w.components, &w.images.witness).unwrap();
    let proof = key.prove_owned(&st, &h, words).unwrap();
    key.verify(&st, &h, &proof).unwrap();
    st.left[1][10 + OFFSET / 8] ^= 1 << (8 * (OFFSET % 8));
    assert!(key.verify(&st, &h, &proof).is_err());
}

#[test]
#[cfg(feature = "proof")]
fn identity_proof_binds_the_output() {
    checks::generated(|| {
        let p = checks::build();
        let input = data(133);
        let (w, st) = execute(&p, Precompile::Identity, &input, 30, 95, Some((0, &input)));
        prove(&p, w, st);
    });
}

fn reference(which: Precompile, input: &[u8]) -> (u64, [u8; 32]) {
    use ripemd::Ripemd160;
    use sha2::{Digest, Sha256};
    let words = input.len().div_ceil(32) as u64;
    match which {
        Precompile::Sha256 => (60 + 12 * words, Sha256::digest(input).into()),
        Precompile::Ripemd160 => {
            let mut output = [0; 32];
            output[12..].copy_from_slice(&Ripemd160::digest(input));
            (600 + 120 * words, output)
        }
        _ => unreachable!(),
    }
}

#[test]
fn streaming_hashes_match_rustcrypto_at_block_and_padding_boundaries() {
    checks::generated(|| {
        let p = checks::build();
        for which in [Precompile::Sha256, Precompile::Ripemd160] {
            for n in [
                0, 1, 3, 27, 28, 31, 32, 33, 55, 56, 57, 63, 64, 65, 119, 120, 127, 128, 179, 239,
            ] {
                let input = data(n);
                let (fee, digest) = reference(which, &input);
                execute(&p, which, &input, fee, 40, Some((0, &digest)));
                execute(&p, which, &input, fee - 1, 32, None);
            }
            let input = b"abc";
            let (fee, digest) = reference(which, input);
            let (w, mut st) = execute(&p, which, input, fee + 1, 17, Some((1, &digest)));
            st.left[1][10 + (OFFSET + 14) / 8] ^= 1 << (8 * ((OFFSET + 14) % 8));
            assert!(!checks::balanced(&p, &w, st.left, vec![]));
        }
    });
}

#[test]
#[cfg(feature = "proof")]
fn verify_multiple_blocks_and_a_second_padding_block() {
    checks::generated(|| {
        let p = checks::build();
        let input = data(120);
        for which in [Precompile::Sha256, Precompile::Ripemd160] {
            let (fee, digest) = reference(which, &input);
            let (w, st) = execute(&p, which, &input, fee + 1, 32, Some((1, &digest)));
            prove(&p, w, st);
        }
    });
}

fn hex(text: &str) -> Vec<u8> {
    assert!(text.len().is_multiple_of(2));
    (0..text.len())
        .step_by(2)
        .map(|i| u8::from_str_radix(&text[i..i + 2], 16).unwrap())
        .collect()
}

fn blake_input(rounds: u32, flag: u8) -> Vec<u8> {
    let mut input = vec![0; 213];
    input[..4].copy_from_slice(&rounds.to_be_bytes());
    input[4..68].copy_from_slice(&hex("48c9bdf267e6096a3ba7ca8485ae67bb2bf894fe72f36e3cf1361d5f3af54fa5d182e6ad7f520e511f6c3e2b8c68059b6bbd41fbabd9831f79217e1319cde05b"));
    input[68..71].copy_from_slice(b"abc");
    input[196] = 3;
    input[212] = flag;
    input
}

#[test]
fn blake2f_rounds_flags_and_lengths() {
    checks::generated(|| {
        let p = checks::build();
        let which = Precompile::Blake2F;
        // EIP-152 examples 4 through 7, with both values of the final flag.
        for (n, flag, output) in [
            (
                0u32,
                1,
                "08c9bcf367e6096a3ba7ca8485ae67bb2bf894fe72f36e3cf1361d5f3af54fa5d282e6ad7f520e511f6c3e2b8c68059b9442be0454267ce079217e1319cde05b",
            ),
            (
                12u32,
                1,
                "ba80a53f981c4d0d6a2797b69f12f6e94c212f14685ac4b74b12bb6fdbffa2d17d87c5392aab792dc252d5de4533cc9518d38aa8dbf1925ab92386edd4009923",
            ),
            (
                12u32,
                0,
                "75ab69d3190a562c51aef8d88f1c2775876944407270c42c9844252c26d2875298743e7f6d5ea2f2d3e8d226039cd31b4e426ac4f2d3d666a610c2116fde4735",
            ),
            (
                1u32,
                1,
                "b63a380cb2897d521994a85234ee2c181b5f844d2c624c002677e9703449d2fba551b3a8333bcdf5f2f7e08993d53923de3d64fcc68c034e717b9293fed7a421",
            ),
        ] {
            let input = blake_input(n, flag);
            let result = hex(output);
            let fee = u64::from(n);
            execute(&p, which, &input, fee, 67, Some((0, &result)));
            execute(&p, which, &input, fee + 5, 33, Some((5, &result)));
            if n != 0 {
                execute(&p, which, &input, fee - 1, 67, None);
            }
        }
        for bad in [2, 3, 128, 255] {
            execute(&p, which, &blake_input(12, bad), 99, 67, None);
        }
        for n in [0, 212, 214] {
            execute(&p, which, &data(n), 1000, 67, None);
        }
        execute(&p, which, &blake_input(u32::MAX, 1), 1000, 67, None);
    });
}
#[test]
#[cfg(feature = "proof")]
fn verify_blake2f() {
    checks::generated(|| {
        let p = checks::build();
        let input = blake_input(12, 1);
        let digest = hex(
            "ba80a53f981c4d0d6a2797b69f12f6e94c212f14685ac4b74b12bb6fdbffa2d17d87c5392aab792dc252d5de4533cc9518d38aa8dbf1925ab92386edd4009923",
        );
        let (w, st) = execute(&p, Precompile::Blake2F, &input, 12, 64, Some((0, &digest)));
        prove(&p, w, st);
    });
}

#[test]
fn compression_rejects_altered_sum_bits() {
    checks::generated(|| {
        let p = checks::build();
        let input = data(13);
        let (fee, digest) = reference(Precompile::Sha256, &input);
        let (mut w, _) = execute(&p, Precompile::Sha256, &input, fee, 32, Some((0, &digest)));
        let i = witness::component_index(witness::id!(evm::precompile::digest::sha::compress));
        let layout = &w.components[i];
        let row = &mut w.images.witness[layout.base.witness..][..layout.stride.witness];
        let component = &p.components[i];
        let sum = component
            .witnesses()
            .find(|w| w.expression.bits() == 32)
            .unwrap();
        for bit in 0..32 {
            let pos = component.witness.bit_offset(sum.location, bit);
            row[pos / 64] ^= 1 << (pos % 64);
            assert!(!component.satisfies(row), "accepted bit {bit}");
            row[pos / 64] ^= 1 << (pos % 64);
        }
    });
}
