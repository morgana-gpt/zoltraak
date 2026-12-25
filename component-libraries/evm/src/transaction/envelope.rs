//! Decode an EIP-2718 envelope, reconstruct its exact signing preimage
//! and verify its sender. Access, blob and authorization sublists are
//! bounded here and consumed by the transaction admission workers.
use super::*;
use crate::{
    account::{narrow, same},
    bytes::is_zero,
    precompile::signature,
};

component_registry!(pub ENVELOPES:[decode,signing_hash]);

pub struct Envelope {
    pub kind: Wire,
    pub nonce: Wire,
    pub tip: Wire,
    pub fee_cap: Wire,
    pub gas_limit: Wire,
    pub destination: Wire,
    pub creation: Wire,
    pub value: Wire,
    pub data: Range,
    pub access: Range,
    pub blob_fee_cap: Wire,
    pub hashes: Range,
    pub authorizations: Range,
    pub signing_hash: Wire,
    pub sender: Wire,
}

const FIELDS: [usize; 19] = [
    8, 64, 256, 256, 32, 160, 1, 256, 32, 32, 32, 32, 256, 32, 32, 32, 32, 256, 160,
];

impl Envelope {
    /// chain_id is a 64-bit chain parameter. A legacy transaction without
    /// replay protection signs the first six fields without the chain ID.
    pub fn read<'cfg, C: CallConvention + 'cfg>(
        call: &mut impl Clock<'cfg, C>,
        input: &Buffer,
        chain_id: Wire,
    ) -> Self {
        let Range { image, end, .. } = input.bytes(call.clock().b);
        let [
            kind,
            nonce,
            tip,
            fee_cap,
            gas_limit,
            destination,
            creation,
            value,
            d0,
            d1,
            a0,
            a1,
            blob_fee_cap,
            h0,
            h1,
            s0,
            s1,
            signing_hash,
            sender,
        ] = call.call_clocked(id!(decode), &[image, end, width(chain_id, 64)], FIELDS);
        let range = |start, end| Range { image, start, end };
        Self {
            kind,
            nonce,
            tip,
            fee_cap,
            gas_limit,
            destination,
            creation,
            value,
            data: range(d0, d1),
            access: range(a0, a1),
            blob_fee_cap,
            hashes: range(h0, h1),
            authorizations: range(s0, s1),
            signing_hash,
            sender,
        }
    }
}

#[scoped]
fn legacy_v(b: &mut Builder, v: Wire, chain: Wire) -> [Wire; 2] {
    let threshold = b.constant(256, &[35, 0, 0, 0]);
    let (offset, plain) = overflowing_sub(b, v, threshold);
    let base = b.constant(256, &[27, 0, 0, 0]);
    let (old, _) = overflowing_sub(b, v, base);
    let adjusted = select(b, plain, old, offset);
    let (parity, id) = b.apply(split, (adjusted, 1));
    let chain = b.apply(zero_ext_high, (chain, 255));
    let empty = zero(b, 255);
    let expected = select(b, plain, empty, chain);
    equal(b, id, expected);
    [parity, b.apply(not, plain)]
}

fn kind(b: &mut Builder<impl Config>, raw: Wire) -> u8 {
    let byte = b.apply(split, (raw, 8)).0;
    let legacy = b.apply(broadcast, (byte, 7, 1));
    if b.branch(legacy) {
        return 0;
    }
    for value in 1..=3 {
        let code = b.constant(8, &[value]);
        let matches = same(b, byte, code);
        if b.branch(matches) {
            return value as u8;
        }
    }
    let last = b.constant(8, &[4]);
    equal(b, byte, last);
    4
}

#[component(wtns_inputs=[32,32,64,64,40])]
pub fn decode(b: &mut Builder) {
    let [image, end, chain] = std::array::from_fn(|i| b.wtns_input(i));
    let none = zero(b, 32);
    let mut call = Clocked::receive(b);
    let [raw] = call.call_clocked(id!(rlp::window), &[image, none, end], [264]);
    let variant = kind(call.b, raw);
    let tag = call.b.constant(8, &[variant as u64]);
    let prefix = call.b.constant(32, &[u64::from(variant != 0)]);
    let mut input = Range {
        image,
        start: prefix,
        end,
    };
    let mut tx = input.list(&mut call);
    input.finish(call.b);
    let start = tx.start;
    if variant != 0 {
        let id = tx.uint(&mut call, 64);
        equal(call.b, id, chain);
    }
    let nonce = tx.uint(&mut call, 64);
    let tip = tx.uint(&mut call, 256);
    let cap = if variant >= 2 {
        tx.uint(&mut call, 256)
    } else {
        tip
    };
    at_most(call.b, tip, cap);
    let gas = tx.uint(&mut call, 32);
    let limit = call.b.constant(32, &[1 << 24]);
    at_most(call.b, gas, limit);
    let [to, len] = tx.word(&mut call, false);
    let to = narrow(call.b, to, 160);
    let creation = is_zero(call.b, len);
    let twenty = call.b.constant(32, &[20]);
    let expected = if variant >= 3 {
        twenty
    } else {
        select(call.b, creation, none, twenty)
    };
    equal(call.b, len, expected);
    let value = tx.uint(&mut call, 256);
    let data = tx.bytes(&mut call);
    let empty = Range {
        image,
        start: none,
        end: none,
    };
    let access = if variant != 0 {
        tx.list(&mut call)
    } else {
        empty
    };
    let (blob_cap, hashes) = if variant == 3 {
        let price = tx.uint(&mut call, 256);
        let hashes = tx.list(&mut call);
        before(call.b, hashes.start, hashes.end);
        (price, hashes)
    } else {
        (zero(call.b, 256), empty)
    };
    let auth = if variant == 4 {
        let list = tx.list(&mut call);
        before(call.b, list.start, list.end);
        list
    } else {
        empty
    };
    let stop = tx.start;
    let [parity, replay] = if variant == 0 {
        let v = tx.uint(&mut call, 256);
        legacy_v(call.b, v, chain)
    } else {
        [tx.uint(&mut call, 1), zero(call.b, 1)]
    };
    let r = tx.uint(&mut call, 256);
    let s = tx.uint(&mut call, 256);
    tx.finish(call.b);
    let low = signature::low_s(call.b, s);
    require(call.b, low);
    let [hash] = call.call_clocked(
        id!(signing_hash),
        &[image, start, stop, tag, replay, chain],
        [256],
    );
    let [valid, address] = signature::signer(&mut call, hash, parity, r, s);
    require(call.b, valid);
    call.reply([
        tag,
        nonce,
        tip,
        cap,
        gas,
        to,
        creation,
        value,
        data.start,
        data.end,
        access.start,
        access.end,
        blob_cap,
        hashes.start,
        hashes.end,
        auth.start,
        auth.end,
        hash,
        address,
    ]);
}

#[component(wtns_inputs=[32,32,32,8,1,64,64,40])]
pub fn signing_hash(b: &mut Builder) {
    let [image, start, end, tag, replay, chain] = std::array::from_fn(|i| b.wtns_input(i));
    let payload = Range { image, start, end };
    let len = payload.len(b);
    let mut hash = Keccak256::new(b);
    let legacy = is_zero(b, tag);
    let typed = b.apply(not, legacy);
    let len_tag = b.apply(zero_ext_high, (typed, 6));
    let tag = b.apply(zero_ext_high, (tag, 256));
    hash.update(
        b,
        Chunk {
            word: tag,
            len: len_tag,
        },
    );
    let suffix = if b.branch(replay) {
        let id = crate::trie::index_chunk(b, chain);
        let zeroes = Chunk {
            word: b.constant(256, &[0x8080, 0, 0, 0]),
            len: b.constant(6, &[2]),
        };
        Some([id, zeroes])
    } else {
        None
    };
    let mut size = len;
    if let Some(chunks) = suffix {
        for chunk in chunks {
            let n = b.apply(zero_ext_high, (chunk.len, 32));
            size = checked_add(b, size, n);
        }
    }
    let prefix = rlp::length_prefix(b, size, true);
    hash.update(b, prefix);
    let mut call = Clocked::receive(b);
    let mut hash = payload.absorb(&mut call, hash);
    if let Some(chunks) = suffix {
        for chunk in chunks {
            hash.update(call.b, chunk);
        }
    }
    let digest = hash.finish_stack(call.b);
    call.reply([digest]);
}
