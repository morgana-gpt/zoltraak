//! EIP-4844 hash vector. The six-blob limit is per transaction.
//! The block's aggregate limit is a separate fork parameter.
use super::*;
use crate::{Context, TxEnvironment};

component_registry!(pub BLOBS:[open,close]);

impl Envelope {
    /// Publish only the authenticated versioned hashes. Keep the count
    /// with the transaction until the last BLOBHASH read is closed.
    pub fn open_environment(&self, ctx: &mut Context<impl CallConvention>, price: Wire) -> Wire {
        let Range { image, start, end } = self.hashes;
        let tx = ctx.hot.transaction();
        ctx.call_clocked(
            id!(open),
            &[tx, self.sender, price, image, start, end],
            [32],
        )[0]
    }
}

pub fn close_environment(ctx: &mut Context<impl CallConvention>, count: Wire) {
    let tx = ctx.hot.transaction();
    ctx.call_tail_only(id!(close), &[tx, count], []);
}

#[component(wtns_inputs=[24,160,256,32,32,32,64,40])]
pub fn open(b: &mut Builder) {
    let [tx, origin, gas_price, image, start, end] = std::array::from_fn(|i| b.wtns_input(i));
    let mut entries = Range { image, start, end };
    let mut call = Clocked::receive(b);
    let mut hashes = Vec::with_capacity(6);
    for _ in 0..6 {
        let done = entries.empty(call.b);
        if call.b.branch(done) {
            break;
        }
        let hash = entries.fixed(&mut call, 32);
        let tag = call.b.apply(split, (hash, 248)).1;
        let expected = call.b.constant(8, &[1]);
        equal(call.b, tag, expected);
        hashes.push(hash);
    }
    entries.finish(call.b);
    TxEnvironment { origin, gas_price }.open(call.b, tx, &hashes);
    let count = call.b.constant(32, &[hashes.len() as u64]);
    call.reply([count]);
}

#[component(wtns_inputs=[24,32,64])]
pub fn close(b: &mut Builder) {
    let [tx, count] = std::array::from_fn(|i| b.wtns_input(i));
    let mut size = 0;
    while size < 6 {
        let n = b.constant(32, &[size]);
        let done = crate::account::same(b, count, n);
        if b.branch(done) {
            break;
        }
        size += 1;
    }
    let n = b.constant(32, &[size]);
    equal(b, count, n);
    TxEnvironment::close(b, tx, size as usize);
    TailOnly::receive(b).reply([]);
}
