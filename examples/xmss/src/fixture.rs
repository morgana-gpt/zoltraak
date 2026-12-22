//! One-layer upstream vectors and distinct, natively verified smoke-test rows.
use super::Claim;
use lean_xmss::{LeanXmssPublicKey, LeanXmssSignature, internals as native};

pub fn unhex<const N: usize>(s: &str) -> [u8; N] {
    assert_eq!(s.len(), 2 * N);
    std::array::from_fn(|i| u8::from_str_radix(&s[2 * i..2 * i + 2], 16).unwrap())
}

pub fn known_answer() -> (Claim, LeanXmssSignature) {
    let mut lines = include_str!("../fixtures/known_answer.hex").lines();
    let claim = Claim {
        public_key: unhex(lines.next().unwrap()),
        message: std::array::from_fn(|i| (7 * i + 3) as u8),
    };
    let sig = LeanXmssSignature::from_bytes(&unhex(lines.next().unwrap()));
    assert!(lean_xmss::verify(
        &LeanXmssPublicKey::from_bytes(&claim.public_key),
        &claim.message,
        &sig
    ));
    (claim, sig)
}

/// Read the public key, message and signature triples exported by the
/// historical one-layer benchmark. Validate the whole batch outside the timer.
pub fn signers(path: &std::path::Path) -> std::io::Result<Vec<super::Input>> {
    use lean_xmss::{PUB_KEY_SIZE, SIG_SIZE};
    let bytes = std::fs::read(path)?;
    let (records, tail) = bytes.as_chunks::<{ PUB_KEY_SIZE + 32 + SIG_SIZE }>();
    if !tail.is_empty() {
        return Err(std::io::Error::other("truncated signer record"));
    }
    records
        .iter()
        .enumerate()
        .map(|(i, row)| {
            let (pk, rest) = row.split_first_chunk().unwrap();
            let (msg, sig) = rest.split_first_chunk().unwrap();
            let sig = LeanXmssSignature::from_bytes(sig.try_into().unwrap());
            if !lean_xmss::verify(&LeanXmssPublicKey::from_bytes(pk), msg, &sig) {
                return Err(std::io::Error::other(format!(
                    "invalid XMSS signature at row {i}"
                )));
            }
            Ok((
                Claim {
                    public_key: *pk,
                    message: *msg,
                },
                sig,
            ))
        })
        .collect()
}

/// For small benchmarks, vary the final sibling of the known-answer signature.
pub fn batch_from(start: usize, count: usize) -> Vec<(Claim, LeanXmssSignature)> {
    let (base, signature) = known_answer();
    let pp = base.public_key[16..].try_into().unwrap();
    let mut index = signature.leaf_index();
    let mut node = native::wots_leaf(
        &pp,
        index,
        &base.message,
        native::sig_randomizer(&signature),
        native::sig_chain_values(&signature),
    )
    .unwrap();
    for (level, sibling) in native::sig_path(&signature)[..31].iter().enumerate() {
        let children = if index & 1 == 0 {
            [node, *sibling]
        } else {
            [*sibling, node]
        };
        index >>= 1;
        node = native::th(
            &pp,
            &native::tweak(native::TWEAK_NODE, level as u32 + 1, index),
            children.as_flattened(),
        );
    }
    (start..start + count)
        .map(|i| {
            let mut sibling = [0; 16];
            sibling[..8].copy_from_slice(&(i as u64).to_le_bytes());
            sibling[8..].copy_from_slice(b"RCS-XMSS");
            let children = if index == 0 {
                [node, sibling]
            } else {
                [sibling, node]
            };
            let root = native::th(
                &pp,
                &native::tweak(native::TWEAK_NODE, 32, 0),
                children.as_flattened(),
            );
            let mut claim = base.clone();
            claim.public_key[..16].copy_from_slice(&root);
            let mut bytes = signature.to_bytes();
            bytes[lean_xmss::SIG_SIZE - 16..].copy_from_slice(&sibling);
            let sig = LeanXmssSignature::from_bytes(&bytes);
            assert!(lean_xmss::verify(
                &LeanXmssPublicKey::from_bytes(&claim.public_key),
                &claim.message,
                &sig
            ));
            (claim, sig)
        })
        .collect()
}
