//! Independent RLP encoding for signed Ethereum test vectors.
use alloy_rlp::{Header, encode};

pub fn list(items: &[Vec<u8>]) -> Vec<u8> {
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

pub fn scalar(bytes: &[u8]) -> Vec<u8> {
    let first = bytes.iter().position(|&x| x != 0).unwrap_or(bytes.len());
    encode(&bytes[first..])
}

pub fn word(n: u64) -> [u64; 4] {
    [n, 0, 0, 0]
}

pub fn number(bytes: &[u8]) -> [u64; 4] {
    let mut raw = [0; 32];
    raw[32 - bytes.len()..].copy_from_slice(bytes);
    std::array::from_fn(|i| u64::from_be_bytes(raw[24 - 8 * i..][..8].try_into().unwrap()))
}

pub fn typed(kind: u8, fields: &[Vec<u8>]) -> Vec<u8> {
    let mut bytes = list(fields);
    if kind != 0 {
        bytes.insert(0, kind);
    }
    bytes
}
