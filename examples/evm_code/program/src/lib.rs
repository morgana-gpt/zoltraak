//! Direct WG1 fixtures. The caller supplies either canonical advice words
//! or a hot context with a paid extent and initialized scratch history.
use evm::{
    Context, Coordinator, Evm, HOT_WIDTHS,
    keccak::{HASHING, Keccak256},
};
use rcs::dsl::build::{custom::keccak, *};

#[component(unconstr_inputs = [32,256,256,256,256,256,256,256,256,256])]
pub fn advised(b: &mut Builder<Evm>) {
    let len = b.to_wtns(b.unconstr_input(0));
    let words: [_; 9] = std::array::from_fn(|i| b.to_wtns(b.unconstr_input(i + 1)));
    let mut sponge = Keccak256::new(b);
    sponge.update_words(b, &words, len);
    let digest = sponge.finish_stack(b);
    b.right(&[len, digest]);
    b.unconstr_return([digest]);
}

#[component(wtns_inputs = HOT_WIDTHS, unconstr_inputs = [26,26])]
pub fn ram(b: &mut Builder<Evm>) {
    let [offset, len] = [0, 1].map(|i| b.to_wtns(b.unconstr_input(i)));
    let mut ctx = Context::receive(b);
    let paid = ctx.paid_range(offset, len);
    let digest = ctx.keccak256(paid);
    ctx.b.wtns_return([digest]);
}

pub struct Target;
impl Program for Target {
    type Config = Evm;
    type State = Coordinator;
    type Inputs = [u64; 37];
    fn build() -> BuiltProgram {
        component_registry!(advised,ram,...HASHING, keccak = 300)
            .target(advised::ID)
            .build(&Evm)
            .unwrap()
    }
    fn inputs() -> Self::Inputs {
        [0; 37]
    }
}
