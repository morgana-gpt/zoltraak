use rcs::dsl::build::*;

#[derive(Default)]
struct ProgramState {
    log: Vec<u64>,
}

trait Log {
    fn append(&mut self, value: u64) -> u64;
}
impl Log for ProgramState {
    fn append(&mut self, value: u64) -> u64 {
        self.log.push(value);
        self.log.len() as u64
    }
}

#[advice(stateful)]
fn visit<T: Spawn>(state: &mut State<T>, target: u64, value: u64) -> u64 {
    let mut out = [0];
    state.spawn(target as usize, &[value], &mut out);
    out[0]
}

#[advice(stateful)]
fn append<T: Log>(state: &mut State<T>, value: u64) -> u64 {
    state.program.append(value)
}

#[advice(pure)]
fn double(x: &u64) -> u64 {
    x * 2
}

#[advice(pure)]
fn unused(_: u64) -> u64 {
    panic!("WG2 only")
}

#[component(inputs=[6])]
fn leaf(b: &mut Builder) {
    let x = b.input(0);
    let [index] = append::apply(b, [x]);
    b.outputs(&[index]);
}

#[component(inputs=[6])]
fn branch(b: &mut Builder) {
    let x = b.input(0);
    let [twice] = double::apply(b, [x]);
    let [a] = visit::apply(b, [id!(leaf), twice]);
    let [c] = visit::apply(b, [id!(leaf), twice]);
    let sum = b.xor(a, c);
    b.outputs(&[sum]);
}

#[component(inputs=[6,6])]
fn root(b: &mut Builder) {
    let target = b.input(0);
    let x = b.input(1);
    let [unused_value] = unused::apply(b, [x]);
    b.left(42, &[unused_value]);
    let [r] = visit::apply(b, [target, x]);
    let [last] = append::apply(b, [r]);
    b.outputs(&[r, r, last]);
}

#[advice(stateful)]
fn wide<T: Log>(state: &mut State<T>, x: u128, y: bool) -> (u128, bool) {
    state.program.append(y as u64);
    (x, !y)
}

#[advice(stateful)]
fn tick<T: Log>(state: &mut State<T>) {
    state.program.append(77);
}

#[advice(pure)]
fn pair(x: u16) -> [u16; 2] {
    [x, !x]
}

#[component(inputs=[7,0,4])]
fn arithmetic(b: &mut Builder) {
    let (x, y, z) = (b.input(0), b.input(1), b.input(2));
    let [a, c] = pair::apply(b, [z]);
    let mask = b.and(a, c);
    let one = b.constant(7, &[1, 0]);
    let p = b.field_mul(x, one);
    let u = b.shift_up(p, 63);
    let v = b.shift_down(p, 65);
    let w = b.xor(u, v);
    let (lo, hi) = b.split(w);
    let rev = b.join(hi, lo);
    let [result, flag] = wide::apply(b, [rev, y]);
    tick::apply(b, []);
    let padded = b.zero_ext_low(z, 7);
    let neg = b.not(z);
    b.outputs(&[result, flag, mask, padded, neg]);
}

component_registry!(COMPONENTS:[root,branch,leaf,arithmetic]);
program_registry!(COMPONENTS);

fn build() -> Program {
    PROGRAM_REGISTRY
        .target(root::ID)
        .build(Config::default())
        .unwrap()
}
