//! EIP-4844 hash vector. The six-blob limit is per transaction.
//! The block's aggregate limit is a separate fork parameter.
use super::*;
use crate::{Context, TxEnvironment};

component_registry!(pub BLOBS:[open,close]);

#[derive(Lanes)]
struct Open {
    tx: Bits<24>,
    origin: Bits<160>,
    gas_price: Bits<256>,
    entries: Range,
}

impl Envelope {
    /// Publish only the authenticated versioned hashes. Keep the count
    /// with the transaction until the last BLOBHASH read is closed.
    pub fn open_environment(
        &self,
        ctx: &mut Context<impl CallConvention>,
        gas_price: Bits<256>,
    ) -> Bits<32> {
        ctx.call_record(
            id!(open),
            Open {
                tx: ctx.hot.clock.tx,
                origin: self.fields.sender,
                gas_price,
                entries: self.hashes(),
            },
        )
    }
}

pub fn close_environment(ctx: &mut Context<impl CallConvention>, count: Bits<32>) {
    let tx = ctx.hot.transaction();
    ctx.call_tail_only(id!(close), &[tx, count.untyped()], []);
}

#[component(wtns_inputs=clocked::<Open>())]
pub fn open(b: &mut Builder) {
    let (
        mut call,
        Open {
            tx,
            origin,
            gas_price,
            mut entries,
        },
    ) = Clocked::receive_record::<Open>(b);
    let mut hashes = Vec::with_capacity(6);
    for _ in 0..6 {
        let done = entries.is_empty(call.b);
        if done.branch(call.b) {
            break;
        }
        let hash = entries.fixed::<256, _>(&mut call).untyped();
        let tag = call.b.apply(split, (hash, 248)).1;
        let expected = call.b.constant(8, &[1]);
        assert_equal(call.b, tag, expected);
        hashes.push(hash);
    }
    entries.finish(call.b);
    TxEnvironment {
        origin: origin.untyped(),
        gas_price: gas_price.untyped(),
    }
    .open(call.b, tx.untyped(), &hashes);
    let count = call.b.constant(32, &[hashes.len() as u64]);
    call.reply([count]);
}

#[component(wtns_inputs=[24,32,64])]
pub fn close(b: &mut Builder) {
    let [tx, count] = std::array::from_fn(|i| b.wtns_input(i));
    let mut size = 0;
    while size < 6 {
        let n = b.constant(32, &[size]);
        let done = equals(b, count, n);
        if b.branch(done) {
            break;
        }
        size += 1;
    }
    let n = b.constant(32, &[size]);
    assert_equal(b, count, n);
    TxEnvironment::close(b, tx, size as usize);
    TailOnly::receive(b).reply([]);
}
