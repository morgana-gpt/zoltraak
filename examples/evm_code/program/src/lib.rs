//! Direct WG1 fixtures. The caller supplies either canonical advice words
//! or a hot context with a paid extent and initialized scratch history.
use evm::{
    CodeLoader, CodeReader, Context, Coordinator, Evm, HOT_WIDTHS,
    code::{IMAGES, close_images},
    keccak::{HASHING, Keccak256},
    trie::{self, TRIE},
};
use rcs::dsl::build::{
    custom::keccak,
    primitives::{join, shift_down, zero_ext_high},
    *,
};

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

#[component(unconstr_inputs=[256,32,256])]
pub fn image(b: &mut Builder<Evm>) {
    let [expected, pc, dst] = [0, 1, 2].map(|i| b.to_wtns(b.unconstr_input(i)));
    let time = b.constant(64, &[(1 << 40) | 2]);
    let code = b.constant(32, &[1]);
    let location = b.apply(join, (pc, code));
    let counters = b.constant(64, &[0]);
    let identity = b.constant(59, &[0]);
    let [id, len, op, jump, valid, imm] = b.call_sync(
        id!(image_inner),
        &[time, location, counters, identity, expected, dst],
        [32, 32, 8, 1, 1, 256],
    );
    close_images(b);
    let [offset, i, n, byte, flag, ok] =
        [pc, id, len, op, jump, valid].map(|x| b.apply(zero_ext_high, (x, 64)));
    let tag = b.constant(64, &[0]);
    b.right(&[tag, expected, offset, dst, i, n, byte, flag, ok, imm]);
    b.unconstr_return([id, len, op, jump, valid, imm]);
}

#[component(wtns_inputs=[64,64,64,59,256,256])]
pub fn image_inner(b: &mut Builder<Evm>) {
    let expected = b.wtns_input(4);
    let dst = b.wtns_input(5);
    let mut ctx = Context::receive(b);
    let image = ctx.load_advised_code(expected);
    ctx.b.assert_and(image.id, image.id, ctx.hot().code_id());
    let pc = ctx.hot().pc();
    let size = ctx.code_len(image.id);
    let op = ctx.code_byte(image.id, pc);
    let jump = ctx.is_jumpdest(image.id, pc);
    let (_, valid) = ctx.jump_target(dst);
    let immediate = ctx.push_immediate(32);
    // Exercise the single-word path and both short and long two-word
    // windows. The independently checked PUSH32 gives their leading bytes.
    for n in [1, 2, 20] {
        let value = ctx.push_immediate(n);
        let prefix = ctx.b.apply(shift_down, (immediate, 256 - 8 * n));
        ctx.b.assert_and(value, value, prefix);
    }
    ctx.b
        .wtns_return([image.id, size, op, jump, valid, immediate]);
}

#[component(wtns_inputs=HOT_WIDTHS,unconstr_inputs=[26,26])]
pub fn ram_code(b: &mut Builder<Evm>) {
    let [offset, len] = [0, 1].map(|i| b.to_wtns(b.unconstr_input(i)));
    let mut ctx = Context::receive(b);
    let paid = ctx.paid_range(offset, len);
    let image = ctx.load_memory_code(paid);
    close_images(ctx.b);
    ctx.b.wtns_return([image.id, image.byte_len, image.digest]);
}

#[component(wtns_inputs=HOT_WIDTHS,unconstr_inputs=[256,32])]
pub fn manual(b: &mut Builder<Evm>) {
    let [word, len] = [0, 1].map(|i| b.to_wtns(b.unconstr_input(i)));
    let empty = b.constant(32, &[0]);
    let mut ctx = Context::receive(b);
    let mut pending = ctx.new_image();
    ctx.append_word(&mut pending, word);
    let a = ctx.seal_image(pending, len);
    let second = ctx.new_image();
    let z = ctx.seal_image(second, empty);
    close_images(ctx.b);
    ctx.b.wtns_return([a, z]);
}

/// The same candidates that the opcode's DAG branches test, with all
/// success bits exposed so this component can run on the direct backend.
#[component(unconstr_inputs=[32,21,256,256])]
pub fn charge(b: &mut Builder<Evm>) {
    use evm::opcodes::gas;
    use rcs::dsl::build::helpers::overflowing_sub;
    let [start, old, offset, len] = [0, 1, 2, 3].map(|i| b.to_wtns(b.unconstr_input(i)));
    let base = b.constant(32, &[30]);
    let (bal, short) = overflowing_sub(b, start, base);
    let (bal, paid) = gas::words(b, bal, len, 6);
    let (offset, extent, bal, expanded) = gas::expansion(b, bal, old, offset, len);
    b.right(&[short, paid, expanded, extent, bal, offset]);
    b.unconstr_return([short, paid, expanded, extent, bal, offset]);
}

#[component(wtns_inputs = [256, 256])]
pub fn state(b: &mut Builder<Evm>) {
    trie::authenticate(b, b.wtns_input(0), b.wtns_input(1));
    b.wtns_return([]);
}

pub struct Target;
impl Program for Target {
    type Config = Evm;
    type State = Coordinator;
    type Inputs = [u64; 37];
    fn build() -> BuiltProgram {
        component_registry!(advised,ram,image,image_inner,ram_code,manual,charge,state,...HASHING,...IMAGES,...TRIE, keccak = 300)
            .target(advised::ID)
            .build(&Evm)
            .unwrap()
    }
    fn inputs() -> Self::Inputs {
        [0; 37]
    }
}
