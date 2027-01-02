//! EIP-4844 hash vector. The six-blob limit is per transaction.
//! The block's aggregate limit is a separate fork parameter.
use super::*;
use crate::{Context, TxEnvironment};

component_registry!(pub BLOBS:[open,close]);

#[derive(Lanes)]
struct Open {
    tx: Bits<24>,
    env: TxEnvironment,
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
                env: TxEnvironment {
                    origin: self.fields.sender,
                    gas_price,
                },
                entries: self.hashes(),
            },
        )
    }
}

pub fn close_environment(ctx: &mut Context<impl CallConvention>, count: Bits<32>) {
    let tx = ctx.hot.clock.tx;
    ctx.call_tail_record::<()>(id!(close), Close { tx, count });
}

#[component(wtns_inputs=clocked::<Open>())]
pub fn open(b: &mut Builder) {
    let (
        mut call,
        Open {
            tx,
            env,
            mut entries,
        },
    ) = Clocked::receive_record::<Open>(b);
    let mut hashes = Vec::with_capacity(6);
    for _ in 0..6 {
        let done = entries.is_empty(call.b);
        if done.branch(call.b) {
            break;
        }
        let hash = entries.fixed::<256, _>(&mut call);
        let (_, tag) = hash.split::<248, 8>(call.b);
        let expected = call.b.literal(1);
        tag.assert_equal(call.b, expected);
        hashes.push(hash);
    }
    entries.finish(call.b);
    env.open(call.b, tx, &hashes);
    let count = call.b.literal::<32>(hashes.len() as u64);
    call.reply_record(count);
}

#[derive(Lanes)]
struct Close {
    tx: Bits<24>,
    count: Bits<32>,
}

#[component(wtns_inputs=crate::tail_only::<Close>())]
pub fn close(b: &mut Builder) {
    let Close { tx, count } = b.input_lanes(0);
    let mut size = 0;
    while size < 6 {
        let n = b.literal(size);
        if count.equals(b, n).branch(b) {
            break;
        }
        size += 1;
    }
    let n = b.literal(size);
    count.assert_equal(b, n);
    TxEnvironment::close(b, tx, size as usize);
    TailOnly::receive(b).reply([]);
}
