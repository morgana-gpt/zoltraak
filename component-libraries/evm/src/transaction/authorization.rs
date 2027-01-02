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

impl Envelope {
    pub fn authorize(&self, ctx: &mut Context<impl CallConvention>, chain: Wire) -> Wire {
        let list = self.authorizations;
        let none = list.empty(ctx.b);
        let zero = zero(ctx.b, 32);
        if ctx.b.branch(none) {
            return zero;
        }
        let [a, c, d] = ctx.hot.registers(ctx.b).wires();
        ctx.call_clocked(
            id!(step),
            &[
                a,
                c,
                d,
                list.image,
                list.start,
                list.end,
                width(chain, 64),
                zero,
            ],
            [32],
        )[0]
    }
}

const WALK: [usize; 10] = [64, 64, 59, 32, 32, 32, 64, 32, 64, 40];
#[component(wtns_inputs=WALK)]
pub fn step(b: &mut Builder) {
    let [a, c, d, image, start, end, chain, gas] = std::array::from_fn(|i| b.wtns_input(i));
    let mut list = Range { image, start, end };
    let mut call = Clocked::receive(b);
    let entry = list.list(&mut call);
    call.call_clocked(
        id!(apply_one),
        &[a, c, d, image, entry.start, entry.end, chain],
        [],
    );
    let item = call.b.constant(32, &[25000]);
    let gas = checked_add(call.b, gas, item);
    let last = list.empty(call.b);
    let again = call.b.apply(not, last);
    let next = [a, c, d, image, list.start, end, chain, gas];
    call.finish_loop(again, &next, (id!(done), &next), [32]);
}

#[component(wtns_inputs=WALK)]
pub fn done(b: &mut Builder) {
    let cost = b.wtns_input(7);
    Clocked::receive(b).reply([cost]);
}

#[component(wtns_inputs=[64,64,59,32,32,32,64,64,40])]
pub fn apply_one(b: &mut Builder) {
    let [a, c, d, image, start, end, chain] = std::array::from_fn(|i| b.wtns_input(i));
    let mut auth = Range { image, start, end };
    let mut call = Clocked::receive(b);
    let claimed = auth.uint(&mut call, 256);
    let delegate = auth.fixed(&mut call, 20);
    let nonce = auth.uint(&mut call, 64);
    let stop = auth.start;
    let v = auth.uint(&mut call, 8);
    let r = auth.uint(&mut call, 256);
    let s = auth.uint(&mut call, 256);
    auth.finish(call.b);

    let b = &mut *call.b;
    let expected = b.apply(zero_ext_high, (chain, 256));
    let global = is_zero(b, claimed);
    let chain_id = select(b, global, expected, claimed);
    let chain_ok = equals(b, expected, chain_id);
    let limit = b.constant(64, &[u64::MAX]);
    let nonce_ok = overflowing_sub(b, nonce, limit).1;
    let (parity, high) = b.apply(split, (v, 1));
    let canonical = is_zero(b, high);
    let low = signature::low_s(b, s);
    let domain = b.and(chain_ok, nonce_ok);
    let signature = b.and(canonical, low);
    let candidate = b.and(domain, signature);
    if !b.branch(candidate) {
        return call.reply([]);
    }

    let magic = b.constant(8, &[5]);
    let replay = zero(b, 1);
    let [digest] = call.call_clocked(
        id!(envelope::signing_hash),
        &[image, start, stop, magic, replay, chain],
        [256],
    );
    let [valid, authority] = signature::signer(&mut call, digest, parity, r, s);
    if call.b.branch(valid) {
        call.with_memory([a, c, d], |ctx| assign(ctx, authority, delegate, nonce));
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
    let one = ctx.b.literal(1);
    let next = ctx.b.typed::<64>(nonce).checked_add(ctx.b, one);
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
