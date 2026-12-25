//! EIP-196 and EIP-1108. The two G1 operations use virtual right padding.
//! A noncanonical point or failed curve check faults the entire child.
use super::curve::Curve;
use super::*;
use crate::bytes::swap_bytes;
use rcs::dsl::build::Dag;

const MODULUS: crate::Word = [
    0x3c20_8c16_d87c_fd47,
    0x9781_6a91_6871_ca8d,
    0xb850_45b6_8181_585d,
    0x3064_4e72_e131_a029,
];

fn group(b: &mut Builder<impl Config>) -> Curve {
    Curve {
        p: b.constant(256, &MODULUS),
        minus_three: zero(b, 1),
        constant: b.constant(256, &[3, 0, 0, 0]),
    }
}

#[component(wtns_inputs=HOT_WIDTHS)]
pub fn ecadd<C>(b: &mut Builder<C>)
where
    C: OpcodeRunner,
{
    run(Context::receive(b), false);
    b.wtns_return([]);
}

#[component(wtns_inputs=HOT_WIDTHS)]
pub fn ecmul<C>(b: &mut Builder<C>)
where
    C: OpcodeRunner,
{
    run(Context::receive(b), true);
    b.wtns_return([]);
}

fn run<C: OpcodeRunner>(mut ctx: Context<C>, multiply: bool) {
    let gas = ctx.b.constant(32, &[if multiply { 6000 } else { 150 }]);
    if !ctx.try_charge(gas) {
        return C::exit(ctx, Outcome::Fault, None);
    }
    let curve = group(ctx.b);
    let z = zero(ctx.b, 256);
    let [x, y, u, v] = if multiply {
        let [x, y, k] = ctx.calldata().load_words_padded::<3>(z);
        [x, y, k, z]
    } else {
        ctx.calldata().load_words_padded::<4>(z)
    };
    let valid = curve.valid(&mut ctx, [x, y]);
    if !ctx.b.branch(valid) {
        return C::exit(ctx, Outcome::Fault, None);
    }
    let result = if multiply {
        curve.linear(&mut ctx, u, [x, y], z, [z, z])
    } else {
        let ok = curve.valid(&mut ctx, [u, v]);
        if !ctx.b.branch(ok) {
            return C::exit(ctx, Outcome::Fault, None);
        }
        curve.add(&mut ctx, [x, y], [u, v])
    };
    let out = result.map(|w| ctx.b.apply(swap_bytes, w));
    ctx.finish_words(out);
}
