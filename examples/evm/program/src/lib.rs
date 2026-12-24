//! Two transactions exercising the context library without any opcode logic.
use evm::{
    Boundary, Catalog, Context, Coordinator, Evm, FrameInfo, Frames, Kv, Outcome, Ram, Rom, Slot,
    Stack, Table,
};
use rcs::dsl::build::{custom::keccak, primitives::*, *};

type B<'a> = Builder<'a, Evm>;
type W = AffineUN;

fn word(b: &mut B, n: u64) -> W {
    b.constant(256, &[n, 0, 0, 0])
}
fn expect(b: &mut B, x: W, n: u64) {
    let mut words = vec![0; x.bits().div_ceil(64)];
    words[0] = n;
    let expected = b.constant(x.bits(), &words);
    b.assert_and(x, x, expected);
}

struct Fixture {
    root: FrameInfo,
    child: FrameInfo,
    storage: Slot,
    local: Slot,
    binding: Slot,
    first: W,
    second: W,
    index: W,
    gas: W,
    budget: W,
    third: W,
    extent: W,
}

fn fixture(b: &mut B) -> Fixture {
    let account = b.constant(160, &[12, 3, 1]);
    let caller = b.constant(160, &[13, 0, 0]);
    let key = word(b, 0);
    let root = FrameInfo {
        account,
        caller,
        value: word(b, 5),
        read_only: b.constant(1, &[0]),
    };
    Fixture {
        root,
        child: FrameInfo {
            caller: account,
            value: word(b, 7),
            ..root
        },
        storage: Table::Storage.at(account, key),
        local: Table::Transient.at(account, key),
        binding: Table::Account.at(account, key),
        first: b.constant(32, &[1]),
        second: b.constant(32, &[2]),
        index: b.constant(32, &[0]),
        gas: b.constant(32, &[200_000]),
        budget: b.constant(32, &[2_000]),
        third: b.constant(21, &[2]),
        extent: b.constant(21, &[3]),
    }
}

#[component(wtns_inputs = [256])]
pub fn echo(b: &mut Builder<Evm>) {
    b.wtns_return([b.wtns_input(0)]);
}

#[advice(stateful)]
pub fn request_word<S: SpawnExt<64>>(
    s: &mut S,
    target: U<64>,
    word: U<256>,
    out: Destination<U<256>>,
) {
    s.spawn(target, &word.words(), &[out.into()]);
}

fn deferred_word(b: &mut B, input: W) -> W {
    let target = id!(echo);
    let [response] = request_word::apply(b, [target, input]);
    let result = b.to_wtns(response);
    b.constrain_call(target, &[input], &[result]);
    result
}

#[component(wtns_inputs = [32,21,1], unconstr_inputs = [64,64,64])]
pub fn root(b: &mut Builder<Evm>) {
    let f = fixture(b);
    let mut catalog = Catalog::default();
    for (i, value) in [0x42, 0x43, 0x99].into_iter().enumerate() {
        let key = b.to_wtns(b.unconstr_input(i));
        let (index, image) = b.apply(split, (key, 32));
        let payload = word(b, value);
        catalog.publish(b, image, index, payload);
    }
    let initial = word(b, 7);
    let initial_code = word(b, 1);
    catalog.open(b, f.storage, initial);
    catalog.open(b, f.binding, initial_code);

    let tx = b.constant(24, &[1]);
    let gas = b.wtns_input(0);
    let extent = b.wtns_input(1);
    let caller = FrameInfo {
        read_only: b.wtns_input(2),
        ..f.root
    };
    let mut ctx = Context::begin(b, tx, f.first, gas, caller);
    let fetched = ctx.fetch(f.index);
    expect(ctx.b, fetched, 0x42);
    // Use replies in reverse order. Each pop needs only the cursor as data,
    // but must observe the preceding push, even when both replies are ready.
    let other = word(ctx.b, 0x24);
    let early = deferred_word(ctx.b, other);
    let result = deferred_word(ctx.b, fetched);
    ctx.push(result);
    let recovered = ctx.pop();
    expect(ctx.b, recovered, 0x42);
    ctx.push(early);
    let second = ctx.pop();
    expect(ctx.b, second, 0x24);
    // Exercise the backend permutation alongside scheduled advice. Its
    // output must be delivered before the dependent stack mutation.
    let blank = ctx.b.constant(1600, &[0; 25]);
    let permuted = ctx.b.keccak_f(id!(keccak), blank);
    let (prefix, _) = ctx.b.apply(split, (permuted, 256));
    ctx.push(prefix);
    let returned = ctx.pop();
    let (first_lane, _) = ctx.b.apply(split, (returned, 64));
    expect(ctx.b, first_lane, 0xf1258f7940e1dde7);
    ctx.push(recovered);
    let index = ctx.b.constant(21, &[0]);
    ctx.grow_memory(extent);
    ctx.store(index, fetched);
    let eight = word(ctx.b, 8);
    let nine = word(ctx.b, 9);
    ctx.set(f.storage, eight);
    ctx.set(f.local, nine);
    let pc = ctx.b.constant(32, &[78]);
    let opcode = ctx.b.constant(8, &[63]);
    ctx.set_instruction(pc, opcode);

    // A successful grandchild installs a code handle. Reverting the child
    // must undo both levels, including the transient write.
    ctx.enter(f.second, f.budget, f.child);
    let from_parent = ctx.load_parent_word(index);
    expect(ctx.b, from_parent, 0x42);
    let nested = ctx.frame_info();
    expect(ctx.b, nested.value, 7);
    ctx.grow_memory(f.extent);
    let dirty = ctx.b.constant(256, &[u64::MAX; 4]);
    ctx.store(f.third, dirty);
    ctx.push(dirty);
    ctx.set(f.storage, dirty);
    let inner_gas = ctx.b.constant(32, &[1_000]);
    ctx.enter(f.second, inner_gas, f.child);
    let thirteen = word(ctx.b, 13);
    let code = word(ctx.b, 2);
    ctx.set(f.storage, thirteen);
    ctx.set(f.binding, code);
    ctx.set(f.local, thirteen);
    ctx.leave(Outcome::Success);
    let value = ctx.get(f.storage);
    expect(ctx.b, value, 13);
    ctx.leave(Outcome::Revert);
    ctx.dispatch_opcode();
    b.wtns_return([]);
}

#[component(wtns_inputs = evm::HOT_WIDTHS)]
pub fn resume(b: &mut Builder<Evm>) {
    let f = fixture(b);
    let mut ctx = Context::receive(b);
    let pc = ctx.hot().pc();
    expect(ctx.b, pc, 78);
    // The height in the incoming hot tuple is the live stack cursor.
    let top = ctx.b.constant(10, &[0]);
    let low = ctx.peek(top);
    ctx.push(low);
    let replacement = word(ctx.b, 0xaa);
    ctx.replace(top, replacement);
    let popped = ctx.pop();
    expect(ctx.b, popped, 0xaa);
    let root_info = ctx.frame_info();
    expect(ctx.b, root_info.value, 5);
    for (key, expected) in [(f.storage, 8), (f.local, 9), (f.binding, 1)] {
        let x = ctx.get(key);
        expect(ctx.b, x, expected);
    }

    let reverted = ctx.load_child_word(f.third);
    let dirty = ctx.b.constant(256, &[u64::MAX; 4]);
    ctx.b.assert_and(reverted, reverted, dirty);

    // The sibling reuses depth one. A partial write must not expose any
    // of the previously dirty word, including its untouched high bytes.
    ctx.enter(f.second, f.budget, f.child);
    let code = ctx.fetch(f.index);
    expect(ctx.b, code, 0x99);
    ctx.grow_memory(f.extent);
    let old = ctx.update_word(f.third, |b, w| {
        let (_, high) = b.apply(split, (w, 8));
        let byte = b.constant(8, &[0x5b]);
        b.apply(join, (byte, high))
    });
    expect(ctx.b, old, 0);
    let updated = ctx.load(f.third);
    expect(ctx.b, updated, 0x5b);
    ctx.push(updated);
    let top = ctx.pop();
    expect(ctx.b, top, 0x5b);
    let seventeen = word(ctx.b, 17);
    ctx.set(f.storage, seventeen);
    ctx.leave(Outcome::Success);
    let from_sibling = ctx.load_child_word(f.third);
    expect(ctx.b, from_sibling, 0x5b);
    let top = ctx.pop();
    expect(ctx.b, top, 0x42);
    let zero = ctx.b.constant(21, &[0]);
    let memory = ctx.load(zero);
    expect(ctx.b, memory, 0x42);
    let remaining = ctx.settle(Outcome::Success);
    expect(b, remaining, 3_453);

    // Persistent state crosses the boundary. Transient state starts empty.
    let tx = b.constant(24, &[2]);
    let mut ctx = Context::begin(b, tx, f.first, f.gas, f.root);
    let current = ctx.get(f.storage);
    let fresh = ctx.get(f.local);
    expect(ctx.b, current, 17);
    expect(ctx.b, fresh, 0);
    let other = word(ctx.b, 99);
    ctx.set(f.storage, other);
    let gas = ctx.settle(Outcome::Fault);
    expect(b, gas, 0);

    b.close_code(f.first, f.index);
    let one = b.constant(32, &[1]);
    b.close_code(f.first, one);
    b.close_code(f.second, f.index);
    let final_value = b.close_slot(f.storage);
    let final_code = b.close_slot(f.binding);
    expect(b, final_value, 17);
    expect(b, final_code, 1);
    b.wtns_return([]);
}

// Synthetic IDs exercise a shared continuation without implementing opcodes.
// The caller uses 63, while id!(resume) denotes the primary ID 8.
component_registry!(pub COMPONENTS: [
    root = 256, echo = 257, keccak = 258,
    resume = 8..=11, resume = 63, resume = 250..=255, ...evm::RESOURCES
]);

pub const PUBLIC_INPUTS: [u64; 3] = [3_474, 1, 0];

pub struct Target;
impl Target {
    /// Private (image, index) pairs exercise both kinds of catalogue step.
    pub fn with_catalog([gas, extent, flag]: [u64; 3]) -> [u64; 6] {
        [gas, extent, flag, 1 << 32, (1 << 32) | 1, 2 << 32]
    }
}

impl Program for Target {
    type Config = Evm;
    type State = Coordinator;
    type Inputs = [u64; 6];
    fn build() -> BuiltProgram {
        COMPONENTS.target(root::ID).build(&Evm).unwrap()
    }
    fn inputs() -> Self::Inputs {
        Self::with_catalog(PUBLIC_INPUTS)
    }
}
