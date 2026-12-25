#[path = "../../common/evm.rs"]
mod checks;
use alloy_rlp::{Header, encode};
use evm::Coordinator;
use k256::ecdsa::SigningKey;
use rcs::{Statement, dsl::build::BuiltProgram};
use sha3::{Digest, Keccak256};

fn list(items: &[Vec<u8>]) -> Vec<u8> {
    let payload = items.concat();
    let mut out = vec![];
    Header {
        list: true,
        payload_length: payload.len(),
    }
    .encode(&mut out);
    out.extend(payload);
    out
}

fn scalar(bytes: &[u8]) -> Vec<u8> {
    let first = bytes.iter().position(|&x| x != 0).unwrap_or(bytes.len());
    encode(&bytes[first..])
}

fn word(n: u64) -> [u64; 4] {
    [n, 0, 0, 0]
}

fn number(bytes: &[u8]) -> [u64; 4] {
    let mut raw = [0; 32];
    raw[32 - bytes.len()..].copy_from_slice(bytes);
    std::array::from_fn(|i| u64::from_be_bytes(raw[24 - 8 * i..][..8].try_into().unwrap()))
}

fn typed(kind: u8, fields: &[Vec<u8>]) -> Vec<u8> {
    let mut bytes = list(fields);
    if kind != 0 {
        bytes.insert(0, kind);
    }
    bytes
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Case {
    Normal,
    LeadingZero,
    BareByte,
    LongLength,
    EmptyList,
    GasCap,
    HighS,
    ShortAddress,
    ZeroDestination,
    WrongChain,
    SixBlobs,
    SevenBlobs,
    BadVersion,
    DuplicateAccess,
    WrongAuthorityNonce,
    SkipAuthorization,
    ClearDelegation,
    WrongAuthorityChain,
    ShortKey,
    ExcessTip,
    BlobUnderpriced,
}

struct Signed {
    raw: Vec<u8>,
    public: Vec<u64>,
}

fn transaction(kind: u8, protected: bool, n: usize, case: Case) -> Signed {
    let data: Vec<_> = (0..n).map(|i| (7 * i + 31) as u8).collect();
    let chain = if case == Case::WrongChain { 2u64 } else { 1 };
    let address = match case {
        Case::ZeroDestination => vec![],
        Case::ShortAddress => vec![0x37; 19],
        _ => vec![0x37; 20],
    };
    let gas = if case == Case::GasCap {
        16_777_217u64
    } else {
        300_000
    };
    let tip = if case == Case::ExcessTip { 26 } else { 3u64 };
    let fee = if kind >= 2 { 25u64 } else { tip };
    let mut fields = vec![];
    if kind != 0 {
        fields.push(encode(chain));
    }
    fields.push(match case {
        Case::LeadingZero => vec![0x82, 0, 5],
        Case::BareByte => vec![0x81, 5],
        Case::LongLength => vec![0xb8, 1, 5],
        _ => encode(5u64),
    });
    fields.push(encode(tip));
    if kind >= 2 {
        fields.push(encode(fee));
    }
    fields.extend([
        encode(gas),
        encode(address.as_slice()),
        encode(7u64),
        encode(data.as_slice()),
    ]);
    if kind != 0 {
        let key = if case == Case::ShortKey {
            encode([4u8; 31])
        } else {
            encode([4u8; 32])
        };
        let slots = list(&[encode([3u8; 32]), key]);
        let item = list(&[encode([2u8; 20]), slots]);
        fields.push(if case == Case::DuplicateAccess {
            list(&[item.clone(), item])
        } else {
            list(&[item])
        });
    }
    let blob_fee = if case == Case::BlobUnderpriced {
        2
    } else if kind == 3 {
        11u64
    } else {
        0
    };
    let mut hash = [0x42; 32];
    hash[0] = if case == Case::BadVersion { 2 } else { 1 };
    let blobs = match case {
        Case::EmptyList => 0,
        Case::SixBlobs => 6,
        Case::SevenBlobs => 7,
        _ => usize::from(kind == 3),
    };
    if kind == 3 {
        fields.push(encode(blob_fee));
        fields.push(list(&vec![encode(hash); blobs]));
    }
    let key = SigningKey::from_slice(&[0x37; 32]).unwrap();
    if kind == 4 {
        let delegation = if case == Case::ClearDelegation {
            [0u8; 20]
        } else {
            [7u8; 20]
        };
        let auth_chain = if case == Case::WrongAuthorityChain {
            3u64
        } else {
            0
        };
        let nonce = if case == Case::WrongAuthorityNonce {
            5u64
        } else {
            6
        };
        let mut fields_auth = vec![encode(auth_chain), encode(delegation), encode(nonce)];
        let authorization = Keccak256::digest(typed(5, &fields_auth));
        let (proof, v) = key.sign_prehash_recoverable(&authorization).unwrap();
        let v = if case == Case::SkipAuthorization {
            2
        } else {
            v.to_byte()
        };
        fields_auth.extend([
            encode(v),
            scalar(&proof.r().to_bytes()),
            scalar(&proof.s().to_bytes()),
        ]);
        let auth = list(&fields_auth);
        fields.push(if case == Case::EmptyList {
            list(&[])
        } else {
            list(&[auth])
        });
    }
    let mut preimage = fields.clone();
    if kind == 0 && protected {
        preimage.extend([encode(chain), encode(0u64), encode(0u64)]);
    }
    let digest = Keccak256::digest(typed(kind, &preimage));
    let public_key = key.verifying_key().to_encoded_point(false);
    let sender = Keccak256::digest(&public_key.as_bytes()[1..]);
    let (sig, recovery) = key.sign_prehash_recoverable(&digest).unwrap();
    let mut parity = recovery.to_byte() as u64;
    let mut s = sig.s().to_bytes();
    if case == Case::HighS {
        s = (-*sig.s()).to_bytes();
        parity ^= 1;
    }
    let v = if kind != 0 {
        parity
    } else if protected {
        35 + 2 * chain + parity
    } else {
        27 + parity
    };
    fields.extend([encode(v), scalar(&sig.r().to_bytes()), scalar(&s)]);
    let raw = typed(kind, &fields);
    let mut public = vec![0x1200, 1];
    public.extend(number(&Keccak256::digest(&raw)));
    public.extend(number(&digest));
    public.extend(number(&sender[12..]));
    public.extend([kind as u64, 5, gas]);
    public.extend(word(tip));
    public.extend(word(fee));
    public.push(address.is_empty() as u64);
    public.extend(number(&address));
    public.extend(word(7));
    public.extend(number(&Keccak256::digest(&data)));
    public.extend(word(blob_fee));
    let tokens: u64 = data.iter().map(|x| if *x == 0 { 1u64 } else { 4 }).sum();
    let access = if case == Case::DuplicateAccess {
        12400
    } else if kind != 0 {
        6200
    } else {
        0
    };
    let create = if address.is_empty() {
        32000 + 2 * (n as u64).div_ceil(32)
    } else {
        0
    };
    let delegation = kind == 4 && case != Case::EmptyList;
    let assigned = delegation
        && !matches!(
            case,
            Case::WrongAuthorityNonce | Case::SkipAuthorization | Case::WrongAuthorityChain
        );
    let regular = 21000 + 4 * tokens + access + create + 25000 * u64::from(delegation);
    let floor = 21000 + 10 * tokens;
    let blob_gas = (blobs.min(6) as u64) << 17;
    public.extend([regular, floor, gas - regular, blob_gas]);
    public.extend(if blobs == 0 { word(0) } else { number(&hash) });
    let priority = tip.min(fee - 2);
    let price = 2 + priority;
    public.extend(word(price));
    public.extend(word(priority));
    public.push(if assigned { 12500 } else { 0 });
    public.extend(word(1));
    public.extend(word(if assigned { 7 } else { 6 }));
    public.extend(word(1_000_000_000 - gas * price - blob_gas * 3));
    public.extend(if assigned && case != Case::ClearDelegation {
        number(&Keccak256::digest([&[0xef, 1, 0][..], &[7; 20]].concat()))
    } else {
        evm::account::EMPTY_CODE_HASH
    });
    Signed { raw, public }
}

fn execute(p: &BuiltProgram, tx: Signed, valid: bool) -> (writer::Witness, Statement) {
    let mut state = Coordinator::default();
    state.supply_input(tx.raw);
    let (rows, []) = witness::wg1(&mut state, &[1]);
    let w = checks::write(&rows, 2);
    let st = Statement {
        counts: w.components.iter().map(|c| c.count as u32).collect(),
        left: vec![tx.public],
        right: vec![],
        log_inv_rate: 1,
    };
    assert_eq!(checks::balanced(p, &w, st.left.clone(), vec![]), valid);
    (w, st)
}

#[test]
fn signing_hash_and_sender_match_for_all_five_envelopes() {
    checks::generated(|| {
        let p = checks::build();
        for (kind, protected, n) in [
            (0, false, 0),
            (0, true, 1),
            (1, false, 55),
            (2, false, 56),
            (3, false, 136),
            (4, false, 257),
        ] {
            execute(&p, transaction(kind, protected, n, Case::Normal), true);
        }
        for kind in [0, 1, 2] {
            execute(&p, transaction(kind, true, 32, Case::ZeroDestination), true);
        }
        for (kind, case) in [
            (1, Case::DuplicateAccess),
            (3, Case::SixBlobs),
            (4, Case::WrongAuthorityNonce),
            (4, Case::SkipAuthorization),
            (4, Case::WrongAuthorityChain),
            (4, Case::ClearDelegation),
        ] {
            execute(&p, transaction(kind, true, 31, case), true);
        }
    })
}

#[test]
fn signed_but_noncanonical_or_forbidden_fields_are_unsatisfied() {
    checks::generated(|| {
        let p = checks::build();
        for (kind, case) in [
            (0, Case::LeadingZero),
            (1, Case::BareByte),
            (2, Case::LongLength),
            (3, Case::EmptyList),
            (4, Case::EmptyList),
            (2, Case::GasCap),
            (2, Case::HighS),
            (1, Case::ShortAddress),
            (3, Case::ZeroDestination),
            (4, Case::ZeroDestination),
            (0, Case::WrongChain),
            (3, Case::WrongChain),
            (3, Case::SevenBlobs),
            (3, Case::BadVersion),
            (1, Case::ShortKey),
            (2, Case::ExcessTip),
            (3, Case::BlobUnderpriced),
        ] {
            execute(&p, transaction(kind, true, 3, case), false);
        }
    })
}

#[cfg(feature = "proof")]
#[test]
fn proof_binds_sender_and_data() {
    use rcs::{
        Verifier,
        verifier::{Profile, pack_wg2},
    };
    checks::generated(|| {
        let p = checks::build();
        let (w, st) = execute(&p, transaction(2, true, 64, Case::Normal), true);
        let key = Verifier::vspark(&p, Profile::default()).unwrap();
        let (h, words) = pack_wg2(key.program(), &w.components, &w.images.witness).unwrap();
        let proof = key.prove_owned(&st, &h, words).unwrap();
        key.verify(&st, &h, &proof).unwrap();
        for index in [2, 6, 10, 34] {
            let mut bad = st.clone();
            bad.left[0][index] ^= 1;
            assert!(key.verify(&bad, &h, &proof).is_err());
        }
    });
}
