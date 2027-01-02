//! EIP-7702 authorizations are processed in order after the sender nonce
//! increment, before the execution checkpoint. An invalid signature or
//! authority skips one tuple. Malformed RLP makes the whole block invalid.
use super::*;
use crate::{
    Context,
    account::{Account, CODE_HASH, NONCE, PRESENT, empty_code_hash},
    bytes::swap_bytes,
    precompile::signature,
};

component_registry!(pub AUTHORIZATIONS:[step,apply_one,done]);

#[derive(Lanes)]
struct Authorization {
    frame: Registers,
    input: Range,
    chain: Bits<64>,
}

#[derive(Lanes)]
struct Walk {
    list: Authorization,
    gas: Bits<32>,
}

impl Envelope {
    pub fn authorize(&self, ctx: &mut Context<impl CallConvention>, chain: Wire) -> Bits<32> {
        let input = self.authorizations();
        let none = input.empty(ctx.b);
        let gas = ctx.b.literal(0);
        if ctx.b.branch(none) {
            return gas;
        }
        let list = Authorization {
            frame: ctx.hot.registers(ctx.b),
            input,
            chain: ctx.b.typed(chain),
        };
        ctx.call_record(id!(step), Walk { list, gas })
    }
}

#[component(wtns_inputs=clocked::<Walk>())]
pub fn step(b: &mut Builder) {
    let (mut call, mut walk) = Clocked::receive_record::<Walk>(b);
    let entry = walk.list.input.list(&mut call);
    let request = Authorization {
        input: entry,
        ..walk.list
    };
    call.call_record::<()>(id!(apply_one), request);
    let item = call.b.literal(25000);
    walk.gas = walk.gas.checked_add(call.b, item);
    let last = walk.list.input.empty(call.b);
    let again = call.b.typed::<1>(last).not(call.b);
    call.finish_record::<Bits<32>>(again, walk, id!(done));
}

#[component(wtns_inputs=clocked::<Walk>())]
pub fn done(b: &mut Builder) {
    let (call, walk) = Clocked::receive_record::<Walk>(b);
    call.reply_record(walk.gas);
}

#[component(wtns_inputs=clocked::<Authorization>())]
pub fn apply_one(b: &mut Builder) {
    let (
        mut call,
        Authorization {
            frame,
            input,
            chain,
        },
    ) = Clocked::receive_record::<Authorization>(b);
    let mut auth = input;
    let claimed = auth.uint::<256, _>(&mut call);
    let delegate = auth.fixed::<160, _>(&mut call);
    let nonce = auth.uint::<64, _>(&mut call);
    let payload = Range {
        end: auth.start,
        ..input
    };
    let v = auth.uint::<8, _>(&mut call);
    let r = auth.uint::<256, _>(&mut call);
    let s = auth.uint::<256, _>(&mut call);
    auth.finish(call.b);

    let b = &mut *call.b;
    let expected = chain.zero_extend(b);
    let global = claimed.is_zero(b);
    let chain_id = global.select(b, expected, claimed);
    let chain_ok = expected.equals(b, chain_id);
    let limit = b.literal(u64::MAX);
    let nonce_ok = nonce.overflowing_sub(b, limit).1;
    let (parity, high) = v.split::<1, 7>(b);
    let canonical = high.is_zero(b);
    let low = signature::low_s(b, s.untyped());
    let domain = chain_ok.and(b, nonce_ok);
    let signature = canonical.and(b, b.typed(low));
    let candidate = domain.and(b, signature);
    if !candidate.branch(b) {
        return call.reply([]);
    }

    let signing = envelope::Signing {
        payload,
        tag: b.literal(5),
        replay: b.literal(0),
        chain,
    };
    let digest: Bits<256> = call.call_record(id!(envelope::signing_hash), signing);
    let [valid, authority] = signature::signer(
        &mut call,
        digest.untyped(),
        parity.untyped(),
        r.untyped(),
        s.untyped(),
    );
    if call.b.branch(valid) {
        call.with_memory(frame, |ctx| {
            assign(ctx, authority, delegate.untyped(), nonce.untyped())
        });
    }
    call.reply([]);
}

/// The only nonempty code allowed on a sender or authority is an
/// authenticated delegation indicator, irrespective of its destination.
pub(crate) fn eligible(ctx: &mut Context<impl CallConvention>, account: Account) -> Wire {
    match account.code().load(ctx) {
        None => ctx.b.constant(1, &[1]),
        Some(image) => ctx.delegation(image.id).0,
    }
}

fn assign(ctx: &mut Context<impl CallConvention>, authority: Wire, delegate: Wire, nonce: Wire) {
    // Access stays warm even on a code or nonce mismatch.
    ctx.touch_account(authority);
    let account = ctx.account(authority);
    let can_set = eligible(ctx, account);
    let current = equals(ctx.b, nonce, account.nonce.untyped());
    let valid = ctx.b.and(can_set, current);
    if !ctx.b.branch(valid) {
        return;
    }
    let credit = ctx.b.constant(32, &[12500]);
    let none = zero(ctx.b, 32);
    let refund = select(ctx.b, account.present.untyped(), credit, none);
    ctx.adjust_refund(refund);
    let hash = delegation_hash(ctx.b, delegate);
    let present = ctx.b.literal(1);
    let next = ctx.b.typed::<64>(nonce).checked_increment(ctx.b);
    ctx.set_account_field(account.address, PRESENT, present);
    ctx.set_account_field(account.address, CODE_HASH, ctx.b.typed(hash));
    ctx.set_account_field(account.address, NONCE, next);
}

fn delegation_hash(b: &mut Builder<impl CallConvention>, delegate: Wire) -> Wire {
    let address = b.apply(zero_ext_low, (delegate, 256));
    let raw = b.apply(swap_bytes, address);
    let raw = b.apply(split, (raw, 160)).0;
    let marker = b.constant(24, &[0x0001ef]);
    let code = b.apply(join, (marker, raw));
    let word = b.apply(zero_ext_high, (code, 256));
    let len = b.constant(6, &[23]);
    let mut hash = Keccak256::new(b);
    hash.update(b, Chunk::padded(word, len));
    let digest = hash.finish_stack(b);
    remember::apply(b, [digest, code]);
    let clear = is_zero(b, delegate);
    let blank = empty_code_hash(b);
    select(b, clear, blank, digest)
}

// A later authorization, call, or sender check can read this code before
// the end of the block. Its preimage is absent from the pre-state witness.
// The journal controls which digest is live. Every read still checks it.
#[advice(ordered)]
pub fn remember<S: EvmState>(s: &mut S, digest: U<256>, code: U<184>) {
    let mut bytes = Vec::with_capacity(24);
    for lane in code.words() {
        bytes.extend(lane.to_le_bytes());
    }
    bytes.truncate(23);
    s.evm().supply_code(digest.words(), bytes);
}
