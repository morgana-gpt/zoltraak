//! A two-access RAM trace with program-defined call and memory headers.
use rcs::dsl::build::{primitives::*, *};

const CALL: u64 = 0;
const MEMORY: u64 = 1;
const INITIAL: [u64; 2] = [10, 20];
const FINAL: [(u64, u32); 2] = [(10, 0), (40, 2)];

#[state_extension]
pub trait RamAccess {
    fn access(&mut self, idx: u32, read: u64, write: u64, time: u32) -> (u32, u32);
}

#[advice(stateful)]
pub fn access<T: RamAccess>(
    state: &mut T,
    idx: u32,
    read: u64,
    write: u64,
    time: u32,
) -> (u32, u32) {
    state.access(idx, read, write, time)
}

#[component(unconstr_inputs = [32,64,64,32])]
pub fn ram(b: &mut Builder) {
    let [idx, read, write, time] = std::array::from_fn(|i| b.to_wtns(b.unconstr_input(i)));
    let [previous, gap] = access::apply(b, [idx, read, write, time]).map(|v| b.to_wtns(v));

    // previous + gap + 1 = time. Recover carry-in from the sum bits.
    // carry-out is majority(previous, gap, carry-in), with no final overflow.
    let one = b.constant(32, &[1]);
    let sum = b.apply(xor, (previous, gap));
    let carry = b.apply(xor, (sum, time));
    b.assert_and(carry, one, one);
    let next = b.apply(shift_down, (carry, 1));
    let lhs = b.apply(xor, (previous, carry));
    let rhs = b.apply(xor, (gap, carry));
    let diff = b.apply(xor, (next, carry));
    b.assert_and(lhs, rhs, diff);

    let before = b.apply(join, (idx, previous));
    let after = b.apply(join, (idx, time));
    let memory = b.constant(64, &[MEMORY]);
    let call = b.constant(64, &[CALL]);
    b.right(&[memory, before, read]);
    b.left(&[memory, after, write]);
    b.right(&[call, id!(ram), idx, read, write, time]);
}

#[advice(stateful)]
pub fn visit<T: SpawnExt<64>>(
    state: &mut T,
    target: U<64>,
    idx: u32,
    read: u64,
    write: u64,
    time: u32,
) {
    state.spawn(target, &[idx.into(), read, write, time.into()], &[]);
}

#[component]
pub fn entry(b: &mut Builder) {
    let memory = b.constant(64, &[MEMORY]);
    let call = b.constant(64, &[CALL]);
    for [idx, read, write, time] in [[1, 20, 30, 1], [1, 30, 40, 2]] {
        let args = [
            id!(ram),
            b.constant(32, &[idx]),
            b.constant(64, &[read]),
            b.constant(64, &[write]),
            b.constant(32, &[time]),
        ];
        visit::apply(b, args);
        b.left(&[&[call][..], &args].concat());
    }
    // This fixture fixes both boundaries in the component itself.
    for (idx, (start, (end, time))) in INITIAL.into_iter().zip(FINAL).enumerate() {
        let first = b.constant(64, &[idx as u64]);
        let last = b.constant(64, &[idx as u64 | (u64::from(time) << 32)]);
        let start = b.constant(64, &[start]);
        let end = b.constant(64, &[end]);
        b.left(&[memory, first, start]);
        b.right(&[memory, last, end]);
    }
}

pub struct Memory(pub [(u64, u32); 2]);
impl Default for Memory {
    fn default() -> Self {
        Self(INITIAL.map(|v| (v, 0)))
    }
}
impl RamAccess for Memory {
    fn access(&mut self, idx: u32, read: u64, write: u64, time: u32) -> (u32, u32) {
        let cell = &mut self.0[idx as usize];
        let (old, previous) = *cell;
        assert_eq!(old, read, "RAM read mismatch");
        assert!(time > previous, "RAM time must increase");
        *cell = (write, time);
        (previous, time - previous - 1)
    }
}
impl Spawn<64> for Memory {
    fn spawn<D: Dispatch>(
        &mut self,
        target: U<64>,
        inputs: &[u64],
        outputs: &[Port],
        dispatcher: &mut D,
    ) {
        dispatcher.dispatch(usize::try_from(target.words()[0]).unwrap(), inputs, outputs);
    }
}

component_registry!(COMPONENTS: [entry, ram]);

pub struct Target;
impl Program for Target {
    type Config = ();
    type State = Memory;
    type Inputs = [u64; 0];
    fn build() -> BuiltProgram {
        COMPONENTS.target(entry::ID).build(&()).unwrap()
    }
    fn inputs() -> Self::Inputs {
        []
    }
}
