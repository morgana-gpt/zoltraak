use super::primitives::*;
use super::*;

fn probe(c: &BuiltComponent, x: AffineUN, call: impl Fn(&[Vec<u64>]) -> Vec<Vec<u64>>) {
    let Source::Application(id, _) = c.expression(x).terms[0].source else {
        panic!()
    };
    let AffineDefinition::Binary(d) = c.definitions()[c.applications()[id].definition].as_ref()
    else {
        panic!()
    };
    d.extract(call).unwrap();
}
fn as_uint<const N: usize>(x: &[u64]) -> U<N>
where
    uint::Width<N>: uint::Storage,
{
    let mut a = <uint::Width<N> as uint::Storage>::zero();
    a.as_mut().copy_from_slice(x);
    U::from_words(a)
}
fn halves(x: &[Vec<u64>]) -> Vec<Vec<u64>> {
    let (a, b) = split::native::<7, 6>(as_uint(&x[0]));
    vec![a.words().to_vec(), b.words().to_vec()]
}
fn concat(x: &[Vec<u64>]) -> Vec<Vec<u64>> {
    vec![
        join::native::<6, 7>(as_uint(&x[0]), as_uint(&x[1]))
            .words()
            .to_vec(),
    ]
}

#[test]
fn affine() {
    let mut b = Builder::new(&(), &[7, 7, 0]);
    let (x, y, bit) = (b.input(0), b.input(1), b.input(2));
    let (lo, hi) = b.apply(split, x);
    let joined = b.apply(join, (lo, hi));
    let mask = b.apply(not, bit);
    let low = b.apply(zero_ext_low, (bit, 7));
    let high = b.apply(zero_ext_high, (bit, 7));
    let shifts = [0, 1, 63, 64, 65, 127, 128, usize::MAX]
        .map(|k| (k, b.apply(shift_up, (x, k)), b.apply(shift_down, (x, k))));
    let before = b.data.ir.defs.len();
    let other = b.apply(shift_up, (y, 1));
    assert_eq!(b.data.ir.defs.len(), before);
    let c = b.finish();
    probe(&c, lo, halves);
    probe(&c, joined, concat);
    probe(&c, mask, |x| {
        vec![not::native::<0>(as_uint(&x[0])).words().to_vec()]
    });
    probe(&c, low, |x| {
        vec![
            zero_ext_low::native::<0, 7>(as_uint(&x[0]))
                .words()
                .to_vec(),
        ]
    });
    probe(&c, high, |x| {
        vec![
            zero_ext_high::native::<0, 7>(as_uint(&x[0]))
                .words()
                .to_vec(),
        ]
    });
    for (k, up, down) in shifts {
        probe(&c, up, |x| {
            vec![shift_up::native::<7>(as_uint(&x[0]), k).words().to_vec()]
        });
        probe(&c, down, |x| {
            vec![shift_down::native::<7>(as_uint(&x[0]), k).words().to_vec()]
        });
    }
    assert_eq!(c.witness.bits, 257);
    assert!(c.boolean.rows.is_empty());
    let w = c.reference(&[&[7, 9], &[2, 3], &[1]]);
    assert_eq!(c.evaluate(joined, &w), [7, 9]);
    assert_eq!(c.evaluate(other, &w), [4, 6]);
    assert_eq!(c.evaluate(mask, &w), [0]);
    assert_eq!(c.evaluate(low, &w), [0, 1 << 63]);
    assert_eq!(c.evaluate(high, &w), [1, 0]);
    let x = 7u128 | (9u128 << 64);
    for (k, u, d) in shifts {
        let limbs = |v: u128| [v as u64, (v >> 64) as u64];
        assert_eq!(c.evaluate(u, &w), limbs(if k >= 128 { 0 } else { x << k }));
        assert_eq!(c.evaluate(d, &w), limbs(if k >= 128 { 0 } else { x >> k }));
    }
}

#[test]
fn constraints() {
    let mut b = Builder::new(&(), &[7, 7, 7]);
    let (a, x, z) = (b.input(0), b.input(1), b.input(2));
    let p = b.field_mul(a, x);
    b.assert_field_mul(a, x, z);
    let t = b.and(a, x);
    b.assert_and(a, x, t);
    let c = b.finish();
    assert_eq!(c.field.rows.len(), 2);
    assert_eq!(c.boolean.rows.len(), 2);
    let w = c.reference(&[&[1, 0], &[4, 2], &[4, 2]]);
    assert!(c.satisfies(&w));
    assert_eq!(c.evaluate(p, &w), [4, 2]);
    let mut bad = c.reference(&[&[1, 0], &[4, 2], &[3, 2]]);
    assert!(!c.satisfies(&bad));
    bad = w;
    let slot = c.witnesses().find(|w| w.expression == t).unwrap();
    bad[c.witness.offset(slot.location) / 64] ^= 1;
    assert!(!c.satisfies(&bad));
}

#[test]
fn witnesses_and_targets_have_independent_roles() {
    let mut b = Builder::new(&(), &[7, 7]);
    let (x, y) = (b.input(0), b.input(1));
    let sum = b.apply(xor, (x, y));
    let product = b.and(sum, y);
    let [advised] = b.advise(
        Advice {
            path: "test::hint",
            stateful: true,
            widths: vec![],
        },
        [x],
        [7],
        [7],
    );
    b.assert_field_mul(product, y, advised);
    b.left(&[sum, product]);
    b.right(&[product, advised]);
    let c = b.finish();

    let witnesses: Vec<_> = c.witnesses().collect();
    assert_eq!(witnesses.len(), 4);
    for (i, expression) in [x, y, product, advised].into_iter().enumerate() {
        let w = witnesses
            .iter()
            .find(|w| w.expression == expression)
            .unwrap();
        assert_eq!(c.witness.offset(w.location), 128 * i);
        assert_eq!(
            c.expression(expression).terms[0].source,
            Source::Witness(*w)
        );
    }
    use Image::*;
    let stores: Vec<_> = c
        .targets()
        .map(|t| {
            let image = t.location.image;
            (
                image,
                c.image_layout(image).offset(t.location),
                t.expression,
            )
        })
        .collect();
    assert_eq!(
        stores,
        [
            (Boolean(0), 0, sum),
            (Boolean(1), 0, y),
            (Boolean(2), 0, product),
            (Field(0), 0, product),
            (Field(1), 0, y),
            (Field(2), 0, advised),
            (Left, 0, sum),
            (Left, 128, product),
            (Right, 0, product),
            (Right, 128, advised),
        ]
    );
}

#[test]
fn packing() {
    let c = Builder::new(&(), &[4, 6, 3, 4, 5, 3]).finish();
    let offsets: Vec<_> =
        c.ir.inputs
            .iter()
            .map(|&x| c.witness.offset(x.location))
            .collect();
    assert_eq!(offsets, [96, 0, 128, 112, 64, 136]);
    assert_eq!(
        c.reference(&[&[1], &[2], &[3], &[4], &[5], &[6]]),
        [2, 5 | (1 << 32) | (4 << 48), 0x603]
    );
    assert_eq!(
        Builder::new(&(), &[4, 6]).finish().witness.stride_words * 4,
        8
    );
    assert_eq!(Builder::new(&(), &[]).finish().witness.stride_words, 0);
}

#[test]
fn invalid() {
    for case in 0..7 {
        assert!(
            std::panic::catch_unwind(|| {
                let mut b = Builder::new(&(), &[0, 1]);
                let x = b.input(0);
                match case {
                    0 => {
                        b.apply(split, x);
                    }
                    1 => {
                        b.apply(zero_ext_low, (b.input(1), 0));
                    }
                    2 => {
                        b.apply(xor, (x, b.input(1)));
                    }
                    3 => {
                        b.apply(not, Builder::new(&(), &[0]).input(0));
                    }
                    4 => {
                        struct BadField;
                        impl Config for BadField {
                            const COMPONENT_ID_N: usize = 6;
                            const FIELD_BITS: usize = 7;
                        }
                        Builder::new(&BadField, &[]);
                    }
                    5 => {
                        b.apply(zero_ext_high, (x, usize::BITS as usize));
                    }
                    _ => {
                        Builder::new(&(), &[63, 63]).finish();
                    }
                }
            })
            .is_err()
        );
    }
}

#[test]
fn declarations() {
    let mut b = Builder::new(&(), &[7, 7, 4]);
    let (x, y, addr) = (b.input(0), b.input(1), b.input(2));
    let (lo, hi) = b.apply(split, x);
    let reversed = b.apply(join, (hi, lo));
    let v = b.apply(not, reversed);
    let u = b.apply(shift_down, (y, 13));
    let z = b.apply(xor, (v, u));
    let t = b.and(z, x);
    let f = b.field_mul(t, y);
    let previous = b.constant(6, &[0]);
    let time = b.constant(6, &[1]);
    b.left(&[addr, time, lo]);
    b.right(&[addr, previous, hi]);
    b.left(&[x, f]);
    b.right(&[x, f]);
    let c = b.finish();
    probe(&c, lo, halves);
    probe(&c, reversed, concat);
    probe(&c, v, |x| {
        vec![not::native::<7>(as_uint(&x[0])).words().to_vec()]
    });
    probe(&c, u, |x| {
        vec![
            shift_down::native::<7>(U::from_words(x[0].as_slice().try_into().unwrap()), 13)
                .words()
                .to_vec(),
        ]
    });
    probe(&c, z, |x| {
        vec![
            xor::native::<7>(
                U::from_words(x[0].as_slice().try_into().unwrap()),
                U::from_words(x[1].as_slice().try_into().unwrap()),
            )
            .words()
            .to_vec(),
        ]
    });
    let w = c.reference(&[&[7, 15], &[99, 23], &[42]]);
    let d = c.declaration();
    assert_eq!(d.maps.len(), 8);
    for (image, expr) in [
        (Image::Boolean(0), z),
        (Image::Boolean(1), x),
        (Image::Boolean(2), t),
        (Image::Field(0), t),
        (Image::Field(1), y),
        (Image::Field(2), f),
    ] {
        assert_eq!(d.evaluate(image, &w), c.evaluate(expr, &w));
    }
    let left = d.evaluate(Image::Left, &w);
    let right = d.evaluate(Image::Right, &w);
    assert_eq!(&left[..4], &right[..4]);
    assert_eq!(&left[4..], [1, 7, 42]);
    assert_eq!(&right[4..], [0, 15, 42]);
    assert_eq!(
        c.permutation[0]
            .tuples
            .iter()
            .map(Vec::len)
            .collect::<Vec<_>>(),
        [3, 2]
    );
}

#[component(inputs=[4,6])]
fn child(b: &mut Builder) {
    b.right(&[id!(child), b.input(0), b.input(1)]);
    b.outputs(&[b.input(1)]);
}
#[component(inputs=[4,6])]
fn parent(b: &mut Builder) {
    let args = [b.input(0), b.input(1)];
    let r = b.input(1);
    b.left(&[id!(child), args[0], r]);
}
component_registry!(BUNDLE:[child as leaf]);
component_registry!(ALL:[parent,...BUNDLE]);
#[test]
fn relink() {
    let other = component_registry!(...BUNDLE,parent=1,);
    for (p, symbols, root) in [
        (
            ALL.target(parent::ID).build(&()).unwrap(),
            ALL.symbols::<2>(),
            0,
        ),
        (
            other.target(parent::ID).build(&()).unwrap(),
            other.symbols::<2>(),
            1,
        ),
    ] {
        assert_eq!(p.root, root);
        assert_eq!(p.symbols, symbols);
        assert_eq!(p.symbols[1 - root], child::ID);
        let c = &p.components[1 - root];
        assert!(c.ir.advice.is_empty());
        let w = c.reference(&[&[1], &[123]]);
        assert_eq!(
            c.declaration().evaluate(Image::Right, &w),
            [(1 - root) as u64, 123, 1]
        );
    }
    let bad = component_registry!(parent = 0, child = 0,);
    assert!(bad.target(parent::ID).build(&()).is_err());
    let missing = component_registry!(parent,);
    assert!(missing.target(parent::ID).build(&()).is_err());
}

#[component(inputs = [C::COMPONENT_ID_N])]
fn forward_id<C: Config>(b: &mut Builder<C>) {
    b.outputs(&[b.input(0), id!(child)]);
}

#[test]
fn component_inputs_and_registry_constants_follow_the_config() {
    struct Width<const N: usize>;
    impl<const N: usize> Config for Width<N> {
        const COMPONENT_ID_N: usize = N;
        const FIELD_BITS: usize = 128;
    }
    component_registry!(FORWARD: [forward_id as entry = 0]);
    component_registry!(REGISTRY: [...BUNDLE, ...FORWARD]);
    const CHILD: usize = literal_id!(REGISTRY; child);
    assert_eq!(CHILD, 1);
    assert_eq!(REGISTRY.names::<2>(), ["entry", "leaf"]);
    fn check_width<const N: usize>(limbs: usize) {
        let p = REGISTRY.target(forward_id::ID).build(&Width::<N>).unwrap();
        assert_eq!(p.root, 0);
        assert_eq!(p.symbols, REGISTRY.symbols::<2>());
        let c = &p.components[p.root];
        assert_eq!(
            c.ir.outputs.iter().map(|x| x.n()).collect::<Vec<_>>(),
            [N, N]
        );
        let mut input = vec![0; limbs];
        input[0] = 1;
        let w = c.reference(&[&input]);
        assert_eq!(c.evaluate_outputs(&w), [input.clone(), input]);
    }
    check_width::<4>(1);
    check_width::<7>(2);
}

trait RamConfig {
    fn address_n(&self) -> usize;
    fn value_n(&self) -> usize;
}

#[builder_extension]
trait RamAccess: Sized {
    fn send<const N: usize>(b: &mut Builder<Self>, args: [AffineUN; N]);
}

#[component(inputs = [b.config().address_n(), <C as RamConfig>::value_n(b.config())])]
fn ram_port<C>(b: &mut Builder<C>)
where
    C: RamConfig + RamAccess,
{
    b.send([b.input(0), b.input(1)]);
}

struct MemoryProgram {
    widths: Vec<usize>,
}
impl Config for MemoryProgram {
    const COMPONENT_ID_N: usize = 4;
    const FIELD_BITS: usize = 128;
}
impl RamAccess for MemoryProgram {
    fn send<const N: usize>(b: &mut Builder<Self>, args: [AffineUN; N]) {
        b.left(&args);
    }
}
impl RamConfig for MemoryProgram {
    fn address_n(&self) -> usize {
        self.widths[0]
    }
    fn value_n(&self) -> usize {
        self.widths[1]
    }
}

component_registry!(RAM: [ram_port]);
component_registry!(WITH_RAM: [child, ...RAM]);

#[test]
fn nested_registry_specializes_a_borrowed_program_config() {
    for widths in [vec![3, 6], vec![5, 7]] {
        let cfg = MemoryProgram { widths };
        let program = WITH_RAM.target(ram_port::ID).build(&cfg).unwrap();
        let ram = &program.components[program.root];
        assert_eq!(
            ram.permutation[0].tuples[0]
                .iter()
                .map(|x| x.expression.n())
                .collect::<Vec<_>>(),
            cfg.widths
        );
    }
}

#[test]
#[should_panic(expected = "width exponent overflow")]
fn reject_invalid_configured_input_before_component_body() {
    let cfg = MemoryProgram {
        widths: vec![usize::BITS as usize, 6],
    };
    let _ = RAM.target(ram_port::ID).build(&cfg);
}

#[test]
fn shared_emitter_reuses_loaded_and_computed_values() {
    let mut b = Builder::new(&(), &[]);
    let advice = |path, stateful| Advice {
        path,
        stateful,
        widths: vec![],
    };
    let [hint] = b.advise(advice("hint", true), [], [], [6]);
    let [a, b1] = b.advise(advice("pair", false), [hint], [6], [6, 6]);
    let product = b.and(a, b1);
    let c = b.finish();

    // Supply the hint as data. No discovery state or call to the hint is needed.
    let mut out = String::new();
    let mut emitter = codegen::Emitter::new(&c.ir, &mut out, &[]);
    emitter.load(c.ir.advice[0].results[0], "recorded", 2);
    emitter.require(product);
    emitter.require(b1);
    emitter.require(product);

    assert!(out.contains("recorded[2..3]"));
    assert!(!out.contains("::hint::invoke"));
    assert_eq!(out.matches("::pair::invoke").count(), 1);
    assert_eq!(out.matches(&format!("let v{}:", product.id)).count(), 1);
}

#[component(inputs = [6])]
fn endpoint(b: &mut Builder) {
    for name in ["x", "y", "z", "x"] {
        b.slot(Slot::Local(name), Direction::Receive, &[6]);
    }
}

#[component(inputs = [])]
fn forward_slot(b: &mut Builder) {
    let slot = b.slot(Slot::Remote(endpoint::ID, "z"), Direction::Send, &[6]);
    let address = (slot.component << b.slot_bits()) | slot.id;
    let header = b.constant(6, &[address as u64]);
    b.left(&[header]);
}

#[test]
fn slots_are_local_metadata_and_resolve_forward_references() {
    let registry = component_registry!(forward_slot = 0, endpoint = 1);
    let program = registry.target(forward_slot::ID).build(&()).unwrap();
    assert_eq!(program.slot_bits, 2);
    assert_eq!(
        program.components[0]
            .declaration()
            .evaluate(Image::Left, &[]),
        [6]
    );
    let receiver = &program.components[1];
    assert_eq!(receiver.witness.bits, 64);
    assert!(receiver.permutation.iter().all(|s| s.tuples.is_empty()));
}

#[component(inputs = [])]
fn bad_slot(b: &mut Builder) {
    b.slot(Slot::Remote(endpoint::ID, "x"), Direction::Receive, &[6]);
}
#[component(inputs = [])]
fn bad_payload(b: &mut Builder) {
    b.slot(Slot::Remote(endpoint::ID, "x"), Direction::Send, &[5]);
}
#[component(inputs = [])]
fn conflicting(b: &mut Builder) {
    b.slot(Slot::Local("x"), Direction::Send, &[5]);
    b.slot(Slot::Local("x"), Direction::Send, &[6]);
}
#[component(inputs = [])]
fn unstable_slots(b: &mut Builder) {
    b.slot(Slot::Local("x"), Direction::Send, &[6]);
    if b.slot_bits() == 0 {
        b.slot(Slot::Local("y"), Direction::Send, &[6]);
    }
}

#[test]
fn reject_invalid_slot_interfaces() {
    macro_rules! reject {
        ($name:ident, $message:literal $(, $other:ident)*) => {{
            let registry = component_registry!($name, $($other,)*);
            let result = registry.target($name::ID).build(&());
            assert!(matches!(result, Err(crate::Error::Description(s)) if s.contains($message)));
        }};
    }
    reject!(forward_slot, "unknown slot");
    reject!(bad_slot, "incompatible", endpoint);
    reject!(bad_payload, "incompatible", endpoint);
    reject!(conflicting, "conflicting");
    reject!(unstable_slots, "changed between passes");
}
