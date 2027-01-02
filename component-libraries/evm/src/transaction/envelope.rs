//! Decode an EIP-2718 envelope, reconstruct its exact signing preimage
//! and verify its sender. Access, blob and authorization sublists are
//! bounded here and consumed by the transaction admission workers.
use super::*;
use crate::precompile::signature;

component_registry!(pub ENVELOPES:[decode,signing_hash]);

/// The four byte spans all belong to the original signed image. Only the
/// endpoints cross the decoder's reply channel.
pub struct Envelope {
    image: Bits<32>,
    pub fields: Fields,
}

#[derive(Lanes)]
pub struct Fields {
    pub kind: Bits<8>,
    pub nonce: Bits<64>,
    pub tip: Bits<256>,
    pub fee_cap: Bits<256>,
    pub gas_limit: Bits<32>,
    pub destination: Bits<160>,
    pub creation: Bits<1>,
    pub value: Bits<256>,
    data: rlp::Bounds,
    access: rlp::Bounds,
    pub blob_fee_cap: Bits<256>,
    hashes: rlp::Bounds,
    authorizations: rlp::Bounds,
    pub signing_hash: Bits<256>,
    pub sender: Bits<160>,
}

#[derive(Lanes)]
struct Decode {
    image: Bits<32>,
    end: Bits<32>,
    chain: Bits<64>,
}

impl Envelope {
    /// A legacy transaction without replay protection signs the first
    /// six fields without the chain ID.
    pub fn read<'cfg, C: CallConvention + 'cfg>(
        call: &mut impl Clock<'cfg, C>,
        input: &Buffer,
        chain_id: Wire,
    ) -> Self {
        let image = input.image;
        let chain = call.clock().b.typed(chain_id);
        let request = Decode {
            image,
            end: input.len,
            chain,
        };
        Self {
            image,
            fields: call.call_record(id!(decode), request),
        }
    }

    pub fn data(&self) -> Range {
        self.fields.data.in_image(self.image)
    }
    pub fn access(&self) -> Range {
        self.fields.access.in_image(self.image)
    }
    pub fn hashes(&self) -> Range {
        self.fields.hashes.in_image(self.image)
    }
    pub fn authorizations(&self) -> Range {
        self.fields.authorizations.in_image(self.image)
    }
}

#[scoped]
fn legacy_v(b: &mut Builder, v: Bits<256>, chain: Bits<64>) -> [Bits<1>; 2] {
    let threshold = b.literal(35);
    let (offset, plain) = v.overflowing_sub(b, threshold);
    let base = b.literal(27);
    let (old, _) = v.overflowing_sub(b, base);
    let adjusted = plain.select(b, old, offset);
    let (parity, id) = adjusted.split::<1, 255>(b);
    let chain = chain.zero_extend(b);
    let empty = b.literal(0);
    let expected = plain.select(b, empty, chain);
    id.assert_equal(b, expected);
    [parity, plain.not(b)]
}

fn kind(b: &mut Builder<impl Config>, raw: Wire) -> u8 {
    let byte = b.apply(split, (raw, 8)).0;
    let legacy = b.apply(broadcast, (byte, 7, 1));
    if b.branch(legacy) {
        return 0;
    }
    for value in 1..=3 {
        let code = b.constant(8, &[value]);
        let matches = equals(b, byte, code);
        if b.branch(matches) {
            return value as u8;
        }
    }
    let last = b.constant(8, &[4]);
    assert_equal(b, byte, last);
    4
}

#[component(wtns_inputs=clocked::<Decode>())]
pub fn decode(b: &mut Builder) {
    let (mut call, Decode { image, end, chain }) = Clocked::receive_record::<Decode>(b);
    let none = call.b.literal(0);
    let mut input = Range {
        image,
        start: none,
        end,
    };
    let raw = input.window(&mut call);
    let variant = kind(call.b, raw.untyped());
    let tag = call.b.literal(variant as u64);
    input.start = call.b.literal(u64::from(variant != 0));
    let mut tx = input.list(&mut call);
    input.finish(call.b);
    let start = tx.start;
    if variant != 0 {
        let id = tx.uint::<64, _>(&mut call);
        id.assert_equal(call.b, chain);
    }
    let nonce = tx.uint(&mut call);
    let tip = tx.uint::<256, _>(&mut call);
    let fee_cap = if variant >= 2 {
        tx.uint(&mut call)
    } else {
        tip
    };
    tip.assert_le(call.b, fee_cap);
    let gas_limit = tx.uint::<32, _>(&mut call);
    let limit = call.b.literal(1 << 24);
    gas_limit.assert_le(call.b, limit);
    let (to, len) = tx.word(&mut call, false);
    let destination = to.checked_narrow(call.b);
    let creation = len.is_zero(call.b);
    let twenty = call.b.literal(20);
    let expected = if variant >= 3 {
        twenty
    } else {
        creation.select(call.b, none, twenty)
    };
    len.assert_equal(call.b, expected);
    let value = tx.uint(&mut call);
    let data = tx.bytes(&mut call).bounds();
    let empty = rlp::Bounds {
        start: none,
        end: none,
    };
    let access = if variant != 0 {
        tx.list(&mut call).bounds()
    } else {
        empty
    };
    let (blob_fee_cap, hashes) = if variant == 3 {
        let price = tx.uint(&mut call);
        let hashes = tx.list(&mut call);
        hashes.start.assert_lt(call.b, hashes.end);
        (price, hashes.bounds())
    } else {
        (call.b.literal(0), empty)
    };
    let authorizations = if variant == 4 {
        let list = tx.list(&mut call);
        list.start.assert_lt(call.b, list.end);
        list.bounds()
    } else {
        empty
    };
    let payload = Range {
        image,
        start,
        end: tx.start,
    };
    let [parity, replay] = if variant == 0 {
        let v = tx.uint(&mut call);
        legacy_v(call.b, v, chain)
    } else {
        [tx.uint(&mut call), call.b.literal(0)]
    };
    let r = tx.uint::<256, _>(&mut call);
    let s = tx.uint::<256, _>(&mut call);
    tx.finish(call.b);
    let low = signature::low_s(call.b, s.untyped());
    require(call.b, low);
    let signing_hash: Bits<256> = call.call_record(
        id!(signing_hash),
        Signing {
            payload,
            tag,
            replay,
            chain,
        },
    );
    let [valid, address] = signature::signer(
        &mut call,
        signing_hash.untyped(),
        parity.untyped(),
        r.untyped(),
        s.untyped(),
    );
    require(call.b, valid);
    let sender = call.b.typed(address);
    call.reply_record(Fields {
        kind: tag,
        nonce,
        tip,
        fee_cap,
        gas_limit,
        destination,
        creation,
        value,
        data,
        access,
        blob_fee_cap,
        hashes,
        authorizations,
        signing_hash,
        sender,
    });
}

/// The EIP-7702 authorization and transaction signing preimages use the
/// same list framing. Only legacy replay protection appends a suffix.
#[derive(Lanes)]
pub(super) struct Signing {
    pub payload: Range,
    pub tag: Bits<8>,
    pub replay: Bits<1>,
    pub chain: Bits<64>,
}

#[component(wtns_inputs=clocked::<Signing>())]
pub fn signing_hash(b: &mut Builder) {
    let Signing {
        payload,
        tag,
        replay,
        chain,
    } = b.input_lanes(0);
    let mut size = payload.len(b);
    let mut hash = Keccak256::new(b);
    let typed = tag.is_zero(b).not(b);
    let len = typed.zero_extend::<6>(b);
    let word = tag.zero_extend(b);
    hash.update(b, Chunk { word, len });
    let suffix = if replay.branch(b) {
        let id = crate::trie::index_chunk(b, chain.untyped());
        let zeroes = Chunk::literal(b, 0x8080, 2);
        Some([id, zeroes])
    } else {
        None
    };
    if let Some(chunks) = suffix {
        for chunk in chunks {
            let n = chunk.size(b);
            size = size.checked_add(b, b.typed(n));
        }
    }
    let prefix = rlp::length_prefix(b, size.untyped(), true);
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
