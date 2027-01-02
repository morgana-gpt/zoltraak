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
    let (a, b) = split::native::<128, 64, 64>(as_uint(&x[0]));
    vec![a.words().to_vec(), b.words().to_vec()]
}
fn concat(x: &[Vec<u64>]) -> Vec<Vec<u64>> {
    vec![
        join::native::<64, 64, 128>(as_uint(&x[0]), as_uint(&x[1]))
            .words()
            .to_vec(),
    ]
}

#[test]
fn affine() {
    let mut b = Builder::new(&(), &[128, 128, 1]);
    let [x, y, bit] = [0, 1, 2].map(|i| b.to_wtns(b.unconstr_input(i)));
    let (lo, hi) = b.apply(split, (x, 64));
    let joined = b.apply(join, (lo, hi));
    let mask = b.apply(not, bit);
    let low = b.apply(zero_ext_low, (bit, 128));
    let high = b.apply(zero_ext_high, (bit, 128));
    let shifts = [0, 1, 63, 64, 65, 127, 128, usize::MAX]
        .map(|k| (k, b.apply(shift_up, (x, k)), b.apply(shift_down, (x, k))));
    let before = b.data.ir.defs.len();
    let other = b.apply(shift_up, (y, 1));
    assert_eq!(b.data.ir.defs.len(), before);
    let c = b.finish();
    probe(&c, lo, halves);
    probe(&c, joined, concat);
    probe(&c, mask, |x| {
        vec![not::native::<1>(as_uint(&x[0])).words().to_vec()]
    });
    probe(&c, low, |x| {
        vec![
            zero_ext_low::native::<1, 128>(as_uint(&x[0]))
                .words()
                .to_vec(),
        ]
    });
    probe(&c, high, |x| {
        vec![
            zero_ext_high::native::<1, 128>(as_uint(&x[0]))
                .words()
                .to_vec(),
        ]
    });
    for (k, up, down) in shifts {
        probe(&c, up, |x| {
            vec![shift_up::native::<128>(as_uint(&x[0]), k).words().to_vec()]
        });
        probe(&c, down, |x| {
            vec![
                shift_down::native::<128>(as_uint(&x[0]), k)
                    .words()
                    .to_vec(),
            ]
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
    let mut b = Builder::new(&(), &[128, 128, 128]);
    let [a, x, z] = [0, 1, 2].map(|i| b.to_wtns(b.unconstr_input(i)));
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
    let mut b = Builder::new(&(), &[128, 128]);
    let [x, y] = [0, 1].map(|i| b.to_wtns(b.unconstr_input(i)));
    let sum = b.apply(xor, (x, y));
    let product = b.and(sum, y);
    let [advised] = b.advise(
        Advice {
            path: "test::hint",
            stateful: true,
            widths: vec![],
        },
        [x.into()],
        [128],
        [128],
    );
    let advised = b.to_wtns(advised);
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
fn private_inputs_and_repeated_materialization() {
    let mut b = Builder::new(&(), &[64, 16, 64]);
    let x = b.unconstr_input(1);
    let y = b.to_wtns(x);
    assert_eq!(y, b.to_wtns(x));
    assert_eq!(y, b.to_wtns(b.unconstr_input(1)));
    b.unconstr_return([b.unconstr_input(0), x, b.unconstr_input(2)]);
    let c = b.finish();
    assert_eq!(c.witnesses().count(), 1);
    assert_eq!(c.witness.bits, 16);
    let w = c.reference(&[&[9], &[10], &[11]]);
    assert_eq!(w, [10]);
    assert_eq!(c.evaluate_outputs(&w), [None, Some(vec![10]), None]);
}

#[test]
#[should_panic(expected = "foreign component handle")]
fn cannot_materialize_another_components_value() {
    let mut b = Builder::new(&(), &[64]);
    b.to_wtns(Builder::new(&(), &[64]).unconstr_input(0));
}

#[test]
fn widths_count_bits_and_single_bit_sources_pack_into_one_word() {
    let mut b = Builder::new(&(), &[1; 64]);
    for i in 0..64 {
        assert_eq!(b.unconstr_input(i).bits(), 1);
        assert_eq!(b.to_wtns(b.unconstr_input(i)).bits(), 1);
    }
    let c = b.finish();
    assert_eq!(c.witness.bits, 64);
    assert_eq!(c.witness.stride_words, 1);
    for (i, source) in c.witnesses().enumerate() {
        assert_eq!(source.location.bits, 1);
        assert_eq!(c.witness.offset(source.location), i);
    }
    assert_eq!(c.reference(&[&[1u64][..]; 64]), [u64::MAX]);
}

#[test]
fn padded_slots_share_buckets_and_ignore_high_bits() {
    let mut b = Builder::new(&(), &[3, 4, 21, 63, 65, 129]);
    for i in 0..6 {
        let x = b.to_wtns(b.unconstr_input(i));
        b.assert_and(x, x, x);
        b.left(&[x]);
        b.right(&[x]);
    }
    let c = b.finish();
    let offsets: Vec<_> = c
        .witnesses()
        .map(|w| c.witness.offset(w.location))
        .collect();
    assert_eq!(offsets, [288, 292, 256, 128, 192, 0]);
    assert_eq!(c.witness.bits, 298);
    let ones = [u64::MAX; 5];
    let values: &[&[u64]] = &[
        &[7],
        &[15],
        &[0x1fffff],
        &[u64::MAX >> 1],
        &[u64::MAX, 1],
        &[u64::MAX, u64::MAX, 1],
    ];
    let w = c.reference(values);
    assert_eq!(
        w,
        [u64::MAX, u64::MAX, u64::MAX >> 1, u64::MAX, 0x3f7_001f_ffff]
    );
    for (src, &value) in c.witnesses().zip(values) {
        assert_eq!(c.witness.read(&ones, src.location), value);
    }
    let d = c.declaration();
    for image in [Image::Boolean(0), Image::Boolean(1), Image::Boolean(2)] {
        assert_eq!(d.evaluate(image, &ones), w);
    }
    // The same inputs occupy exactly 285 consecutive permutation bits.
    for image in [Image::Left, Image::Right] {
        assert_eq!(c.image_layout(image).bits, 285);
        let mut expected = ones;
        expected[4] = (1 << 29) - 1;
        assert_eq!(d.evaluate(image, &ones), expected);
    }
}

#[test]
fn packing() {
    let packed = |ns: &[usize]| {
        let mut b = Builder::new(&(), ns);
        for i in 0..ns.len() {
            b.to_wtns(b.unconstr_input(i));
        }
        b.finish()
    };
    let c = packed(&[16, 64, 8, 16, 32, 8]);
    let offsets: Vec<_> = c
        .witnesses()
        .map(|x| c.witness.offset(x.location))
        .collect();
    assert_eq!(offsets, [96, 0, 128, 112, 64, 136]);
    assert_eq!(
        c.reference(&[&[1], &[2], &[3], &[4], &[5], &[6]]),
        [2, 5 | (1 << 32) | (4 << 48), 0x603]
    );
    assert_eq!(packed(&[16, 64]).witness.stride_words * 4, 8);
    assert_eq!(Builder::new(&(), &[]).finish().witness.stride_words, 0);
}

#[test]
fn invalid() {
    for case in 0..7 {
        assert!(
            std::panic::catch_unwind(|| {
                let mut b = Builder::new(&(), &[1, 2]);
                let x = b.to_wtns(b.unconstr_input(0));
                let y = b.to_wtns(b.unconstr_input(1));
                match case {
                    0 => {
                        b.apply(split, (x, 1));
                    }
                    1 => {
                        b.apply(zero_ext_low, (y, 1));
                    }
                    2 => {
                        b.apply(xor, (x, y));
                    }
                    3 => {
                        let mut other = Builder::new(&(), &[1]);
                        b.apply(not, other.to_wtns(other.unconstr_input(0)));
                    }
                    4 => {
                        struct BadField;
                        impl Config for BadField {
                            const WORD_BITS: usize = 64;
                            type Metadata = ();
                            const COMPONENT_ID_BITS: usize = 64;
                            const FIELD_BITS: usize = 7;
                        }
                        Builder::new(&BadField, &[]);
                    }
                    5 => {
                        b.apply(zero_ext_high, (x, uint::MAX_BITS * 2));
                    }
                    _ => {
                        let mut overflow = Builder::new(&(), &[1usize << (usize::BITS - 1); 2]);
                        overflow.to_wtns(overflow.unconstr_input(0));
                        overflow.to_wtns(overflow.unconstr_input(1));
                        overflow.finish();
                    }
                }
            })
            .is_err()
        );
    }
}

#[test]
fn declarations() {
    let mut b = Builder::new(&(), &[128, 128, 16]);
    let [x, y, addr] = [0, 1, 2].map(|i| b.to_wtns(b.unconstr_input(i)));
    let (lo, hi) = b.apply(split, (x, 64));
    let reversed = b.apply(join, (hi, lo));
    let v = b.apply(not, reversed);
    let u = b.apply(shift_down, (y, 13));
    let z = b.apply(xor, (v, u));
    let t = b.and(z, x);
    let f = b.field_mul(t, y);
    let previous = b.constant(64, &[0]);
    let time = b.constant(64, &[1]);
    b.left(&[addr, time, lo]);
    b.right(&[addr, previous, hi]);
    b.left(&[x, f]);
    b.right(&[x, f]);
    let c = b.finish();
    probe(&c, lo, halves);
    probe(&c, reversed, concat);
    probe(&c, v, |x| {
        vec![not::native::<128>(as_uint(&x[0])).words().to_vec()]
    });
    probe(&c, u, |x| {
        vec![
            shift_down::native::<128>(U::from_words(x[0].as_slice().try_into().unwrap()), 13)
                .words()
                .to_vec(),
        ]
    });
    probe(&c, z, |x| {
        vec![
            xor::native::<128>(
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
    // Both sides start with the 16-bit address, followed by two 64-bit lanes.
    assert_eq!(&left[..2], &[42 | (1 << 16), 7 << 16]);
    assert_eq!(&right[..2], &[42, 15 << 16]);
    assert_eq!(&left[2..], &right[2..]);
    assert_eq!(
        c.permutation[0]
            .tuples
            .iter()
            .map(Vec::len)
            .collect::<Vec<_>>(),
        [3, 2]
    );
}

#[component(unconstr_inputs = [16,64])]
fn child(b: &mut Builder) {
    let [x, y] = std::array::from_fn(|i| b.to_wtns(b.unconstr_input(i)));
    b.right(&[id!(child), x, y]);
    b.unconstr_return([y]);
}
#[component(unconstr_inputs = [16,64])]
fn parent(b: &mut Builder) {
    let args = [
        b.to_wtns(b.unconstr_input(0)),
        b.to_wtns(b.unconstr_input(1)),
    ];
    let r = b.to_wtns(b.unconstr_input(1));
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
            [(1 - root) as u64, 1 | (123 << 16), 0]
        );
    }
    let bad = component_registry!(parent = 0, child = 0,);
    assert!(bad.target(parent::ID).build(&()).is_err());
    let missing = component_registry!(parent,);
    assert!(missing.target(parent::ID).build(&()).is_err());
}

#[component(unconstr_inputs = [C::COMPONENT_ID_BITS])]
fn forward_id<C: Config>(b: &mut Builder<C>) {
    let x = b.to_wtns(b.unconstr_input(0));
    b.unconstr_return([x, id!(child)]);
}

#[test]
fn component_inputs_and_registry_constants_follow_the_config() {
    struct Width<const N: usize>;
    impl<const N: usize> Config for Width<N> {
        const WORD_BITS: usize = 64;
        type Metadata = ();
        const COMPONENT_ID_BITS: usize = N;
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
            c.ir.outputs.iter().map(|x| x.bits()).collect::<Vec<_>>(),
            [N, N]
        );
        let mut input = vec![0; limbs];
        input[0] = 1;
        let w = c.reference(&[&input]);
        assert_eq!(c.evaluate_outputs(&w), [Some(input.clone()), Some(input)]);
    }
    check_width::<16>(1);
    check_width::<128>(2);
}

trait RamConfig: Config {
    fn address_bits(&self) -> usize;
    fn value_bits(&self) -> usize;
}

#[builder_extension]
trait RamAccess: Config + Sized {
    fn send<const N: usize>(b: &mut Builder<Self>, args: [AffineUN; N]);
}

#[component(unconstr_inputs = [b.config().address_bits(), <C as RamConfig>::value_bits(b.config())])]
fn ram_port<C>(b: &mut Builder<C>)
where
    C: RamConfig + RamAccess,
{
    let args = [
        b.to_wtns(b.unconstr_input(0)),
        b.to_wtns(b.unconstr_input(1)),
    ];
    b.send(args);
}

struct MemoryProgram {
    widths: Vec<usize>,
}
impl Config for MemoryProgram {
    const WORD_BITS: usize = 64;
    type Metadata = ();
    const COMPONENT_ID_BITS: usize = 16;
    const FIELD_BITS: usize = 128;
}
impl RamAccess for MemoryProgram {
    fn send<const N: usize>(b: &mut Builder<Self>, args: [AffineUN; N]) {
        b.left(&args);
    }
}
impl RamConfig for MemoryProgram {
    fn address_bits(&self) -> usize {
        self.widths[0]
    }
    fn value_bits(&self) -> usize {
        self.widths[1]
    }
}

component_registry!(RAM: [ram_port]);
component_registry!(WITH_RAM: [child, ...RAM]);

#[test]
fn nested_registry_specializes_a_borrowed_program_config() {
    for widths in [vec![8, 64], vec![32, 128]] {
        let cfg = MemoryProgram { widths };
        let program = WITH_RAM.target(ram_port::ID).build(&cfg).unwrap();
        let ram = &program.components[program.root];
        assert_eq!(
            ram.permutation[0].tuples[0]
                .iter()
                .map(|x| x.expression.bits())
                .collect::<Vec<_>>(),
            cfg.widths
        );
    }
}

#[test]
#[should_panic(expected = "expected a positive bit width")]
fn reject_invalid_configured_input_before_component_body() {
    let cfg = MemoryProgram {
        widths: vec![0, 64],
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
    let [hint] = b.advise(advice("hint", true), [], [], [64]);
    let [a, b1] = b.advise(advice("pair", false), [hint], [64], [64, 64]);
    let [a, b1] = [a, b1].map(|v| b.to_wtns(v));
    let product = b.and(a, b1);
    let c = b.finish();

    // Supply the hint as data. No discovery state or call to the hint is needed.
    let mut out = String::new();
    let p = BuiltProgram::link(0, vec![("root", c)]);
    p.plan_frames();
    let c = &p.components[0];
    let mut deps = GeneratedUnit::default();
    let mut emitter = codegen::Emitter::new(&c.ir, &mut out, &mut deps);
    emitter.load(c.ir.advice[0].results[0], "recorded", 2);
    emitter.require(product);
    emitter.require(b1);
    emitter.require(product);

    assert!(out.contains("recorded[2..3]"));
    assert!(!out.contains("::hint::invoke"));
    assert_eq!(out.matches("::pair::invoke").count(), 1);
    assert_eq!(out.matches(&format!("let v{}:", product.id)).count(), 1);
}

#[test]
fn nested_bags_preserve_children_without_group_padding() {
    let mut b = Builder::new(&(), &[64, 16, 16, 8, 64, 16]);
    b.allocation_group("test", |b| {
        b.to_wtns(b.unconstr_input(0));
        b.allocation_group("test", |b| {
            b.to_wtns(b.unconstr_input(1));
            b.to_wtns(b.unconstr_input(2));
        });
        b.to_wtns(b.unconstr_input(3));
    });
    b.to_wtns(b.unconstr_input(4));
    b.to_wtns(b.unconstr_input(5));
    let c = b.finish();
    assert_eq!(c.witness.bits, 104 + 64 + 16);
    let offsets: Vec<_> = c
        .witnesses()
        .map(|w| c.witness.offset(w.location))
        .collect();
    assert_eq!(offsets, [0, 128, 144, 176, 64, 160]);
    // The 104-bit outer group exports 64, 32 and 8. The inner pair
    // stays together even though another 16-bit slot is in the parent.
    let mut groups = Vec::new();
    fn walk(bags: &[Bag], groups: &mut Vec<(usize, usize)>) {
        for bag in bags {
            if let Bag::Group { id, bits, children } = bag {
                if *id != 0 {
                    groups.push((*id, *bits));
                }
                walk(children, groups);
            }
        }
    }
    walk(c.witness.bags(), &mut groups);
    assert_eq!(groups, [(1, 64), (1, 32), (2, 32), (1, 8)]);
}

#[test]
fn repeated_groups_keep_all_five_layouts_aligned() {
    let mut b = Builder::new(&(), &[128; 4]);
    for i in 0..2 {
        b.allocation_group("test", |b| {
            let x = b.to_wtns(b.unconstr_input(2 * i));
            let y = b.to_wtns(b.unconstr_input(2 * i + 1));
            b.assert_and(x, x, x);
            b.assert_field_mul(x, y, y);
            b.left(&[x]);
            b.right(&[y]);
        });
    }
    b.allocation_group("test", |_| ());
    let c = b.finish();
    fn group_ids<K>(layout: &Layout<K>) -> Vec<usize> {
        let [
            Bag::Group {
                id: 0, children, ..
            },
        ] = layout.bags()
        else {
            panic!()
        };
        children
            .iter()
            .map(|child| match child {
                Bag::Group { id, .. } => *id,
                _ => panic!(),
            })
            .collect()
    }
    assert_eq!(group_ids(&c.witness), [1, 2]);
    for image in vspark::IMAGES {
        let layout = c.image_layout(image);
        assert_eq!(group_ids(layout), [1, 2]);
        assert_eq!(layout.bits, 256);
        for (i, t) in c
            .targets()
            .filter(|t| t.location.image == image)
            .enumerate()
        {
            assert_eq!(layout.offset(t.location), i * 128);
        }
    }
    let w = c.reference(&[&[1, 0], &[7, 9], &[1, 0], &[11, 13]]);
    assert!(c.satisfies(&w));
    assert_eq!(c.declaration().evaluate(Image::Right, &w), [7, 9, 11, 13]);
}

#[test]
fn nested_subword_groups_share_one_word() {
    let mut b = Builder::new(&(), &[1; 64]);
    for i in 0..8 {
        b.allocation_group("test", |b| {
            for j in 0..8 {
                b.allocation_group("test", |b| {
                    let x = b.to_wtns(b.unconstr_input(i * 8 + j));
                    b.assert_and(x, x, x);
                    b.left(&[x]);
                    b.right(&[x]);
                });
            }
        });
    }
    let c = b.finish();
    assert_eq!(c.witness.stride_words, 1);
    assert_eq!(c.reference(&[&[1u64][..]; 64]), [u64::MAX]);
    for image in vspark::IMAGES {
        let layout = c.image_layout(image);
        if matches!(image, Image::Field(_)) {
            assert!(layout.bags().is_empty());
        } else {
            assert_eq!(layout.bits, 64);
            assert_eq!(layout.stride_words, 1);
        }
    }
}

#[test]
fn emit_deep_shared_chain_in_both_phases() {
    const DEPTH: usize = 32_768;
    let mut b = Builder::new(&(), &[64]);
    let mut x = b.to_wtns(b.unconstr_input(0));
    for _ in 0..DEPTH {
        x = b.apply(not, x);
    }
    // Both roots share the same producer, which should only be emitted once.
    b.unconstr_return([x, x]);
    b.left(&[x, x]);
    let p = BuiltProgram::link(0, vec![("root", b.finish())]);
    for emit in [BuiltProgram::emit_wg1::<()>, BuiltProgram::emit_wg2] {
        assert_eq!(
            emit(&p)
                .matches("kernel_rcs__dsl__build__primitives__not::apply_")
                .count(),
            DEPTH
        );
    }
    assert!(p.lower_sparse(Default::default()).is_err());
    probe(&p.components[0], x, |v| vec![vec![!v[0][0]]]);
    let sparse = p.lower_sparse(Default::default()).unwrap();
    // An even number of NOTs leaves the original word in both lanes.
    assert_eq!(sparse.tensor.len(), 128);
    for e in sparse.tensor {
        assert!(e.row < 2);
        assert_eq!(e.coefficient, [1 << e.column.unwrap(), 0]);
    }
}

#[test]
fn phases_share_record_offsets_but_select_independent_roots() {
    let mut b = Builder::new(&(), &[65, 8]);
    let advice = |path, stateful| Advice {
        path,
        stateful,
        widths: vec![],
    };
    let [unused, hint] = b.advise(advice("effect", true), [], [], [129, 8]);
    let [shared] = b.advise(
        advice("shared", false),
        [hint, b.unconstr_input(1)],
        [8, 8],
        [8],
    );
    let [discover] = b.advise(advice("discover", false), [shared], [8], [8]);
    let [write] = b.advise(advice("write_only", false), [shared], [8], [8]);
    let [_] = b.advise(advice("dead", false), [unused], [129], [8]);
    b.unconstr_return([discover]);
    b.to_wtns(write);
    let program = BuiltProgram::link(0, vec![("root", b.finish())]);
    // Generate in reverse order to exercise WG2 without any WG1 initialization.
    let writer = program.emit_wg2();
    let discovery = program.emit_wg1::<()>();
    for code in [&discovery, &writer] {
        assert_eq!(code.matches("::shared::invoke").count(), 1);
        assert!(!code.contains("::dead::invoke"));
    }
    assert!(discovery.contains("::discover::invoke"));
    assert!(!discovery.contains("::write_only::invoke"));
    assert!(discovery.contains("::effect::invoke"));
    assert!(discovery.contains("let mut frame = [0u64;2]"));
    assert!(!writer.contains("::effect::invoke"));
    assert!(!writer.contains("::discover::invoke"));
    assert!(writer.contains("::write_only::invoke"));
    assert!(writer.contains("advice[0..1]"));
    assert!(writer.contains("inputs[0..1]"));
}

#[test]
fn permutation_declarations_do_not_change_discovery() {
    let build = |constrain: bool| {
        let mut b = Builder::new(&(), &[64]);
        let x = b.to_wtns(b.unconstr_input(0));
        let [r] = b.advise(
            Advice {
                path: "effect",
                stateful: true,
                widths: vec![],
            },
            [x.into()],
            [64],
            [64],
        );
        let y = b.to_wtns(r);
        if constrain {
            let header = b.constant(64, &[123]);
            b.left(&[header, x, y]);
            b.right(&[header, y, x]);
        }
        BuiltProgram::link(0, vec![("root", b.finish())])
    };
    let plain = build(false);
    let constrained = build(true);
    assert_eq!(plain.emit_wg1::<()>(), constrained.emit_wg1::<()>());
    assert_ne!(plain.emit_wg2(), constrained.emit_wg2());
}

mod typed_operations {
    use super::*;

    #[derive(Lanes)]
    struct Pair {
        first: AffineU<3>,
        second: AffineU<2>,
    }

    #[test]
    fn record_packing_uses_zero_padding_and_rejects_noncanonical_inputs() {
        let mut b = Builder::new(&(), &[7]);
        let raw = b.to_wtns(b.unconstr_input(0));
        let pair: Pair = b.unpack_lanes(raw);
        let (first, second) = (pair.first, pair.second);
        let packed = b.pack_lanes::<5>(pair);
        let padded = b.pack_lanes::<7>(packed);
        let c = b.finish();
        probe(&c, first.untyped(), |x| {
            let (lo, hi) = split::native::<7, 3, 4>(as_uint(&x[0]));
            vec![lo.words().to_vec(), hi.words().to_vec()]
        });
        probe(&c, second.untyped(), |x| {
            let (lo, hi) = split::native::<4, 2, 2>(as_uint(&x[0]));
            vec![lo.words().to_vec(), hi.words().to_vec()]
        });
        probe(&c, packed.untyped(), |x| {
            vec![
                join::native::<3, 2, 5>(as_uint(&x[0]), as_uint(&x[1]))
                    .words()
                    .to_vec(),
            ]
        });
        probe(&c, padded.untyped(), |x| {
            vec![
                zero_ext_high::native::<5, 7>(as_uint(&x[0]))
                    .words()
                    .to_vec(),
            ]
        });
        for value in 0..128 {
            let w = c.reference(&[&[value]]);
            assert_eq!(c.satisfies(&w), value < 32);
            assert_eq!(c.evaluate(first.untyped(), &w), [value & 7]);
            assert_eq!(c.evaluate(second.untyped(), &w), [(value >> 3) & 3]);
            assert_eq!(c.evaluate(padded.untyped(), &w), [value & 31]);
        }
    }

    #[test]
    #[should_panic(expected = "record exceeds packed width")]
    fn record_cannot_be_packed_into_a_short_word() {
        let mut b = Builder::new(&(), &[]);
        let first = b.literal(0);
        let second = b.literal(0);
        b.pack_lanes::<4>(Pair { first, second });
    }

    #[test]
    fn dynamic_width_and_packing_preserve_low_first_order() {
        let mut b = Builder::new(&(), &[]);
        let low = b.literal::<5>(0x12).untyped();
        let high = b.literal::<8>(0xab).untyped();
        assert_eq!(helpers::join_words(&mut b, &[low]), low.expect_width(5));
        let packed = helpers::join_words(&mut b, &[low, high]).expect_width(13);
        let c = b.finish();
        probe(&c, packed, |x| {
            vec![
                join::native::<5, 8, 13>(as_uint(&x[0]), as_uint(&x[1]))
                    .words()
                    .to_vec(),
            ]
        });
        assert_eq!(c.evaluate(packed, &c.reference(&[])), [0x12 | (0xab << 5)]);
    }

    #[test]
    #[should_panic(expected = "invalid affine lane width")]
    fn mismatched_dynamic_width_is_rejected_at_build_time() {
        Builder::new(&(), &[])
            .literal::<8>(1)
            .untyped()
            .expect_width(7);
    }

    #[test]
    fn low_bits_and_checked_narrowing_have_different_constraints() {
        let mut b = Builder::new(&(), &[9]);
        let raw = b.to_wtns(b.unconstr_input(0));
        let x = b.typed::<9>(raw);
        assert_eq!(x.checked_narrow::<9>(&mut b), x);
        let lo = x.low::<8>(&mut b);
        let narrowed = x.checked_narrow::<8>(&mut b);
        let (byte, flag) = x.split::<8, 1>(&mut b);
        let joined: AffineU<9> = byte.join(&mut b, flag);
        let c = b.finish();
        assert_eq!(c.witnesses().count(), 1);
        probe(&c, lo.untyped(), |x| {
            let (l, h) = split::native::<9, 8, 1>(as_uint(&x[0]));
            vec![l.words().to_vec(), h.words().to_vec()]
        });
        probe(&c, joined.untyped(), |x| {
            vec![
                join::native::<8, 1, 9>(as_uint(&x[0]), as_uint(&x[1]))
                    .words()
                    .to_vec(),
            ]
        });
        for (n, ok) in [(0, true), (255, true), (256, false), (511, false)] {
            let w = c.reference(&[&[n]]);
            assert_eq!(c.satisfies(&w), ok);
            assert_eq!(c.evaluate(joined.untyped(), &w), [n]);
            for v in [lo, narrowed] {
                assert_eq!(c.evaluate(v.untyped(), &w), [n & 255]);
            }
        }
    }

    #[test]
    fn literal_and_sign_extension_cross_limb_boundaries() {
        let mut b = Builder::new(&(), &[]);
        let byte = b.literal::<8>(0x80);
        let signed = byte.sign_extend::<65>(&mut b);
        let unsigned = b.literal::<65>(0x80);
        let c = b.finish();
        probe(&c, signed.untyped(), |x| {
            vec![
                sign_ext_high::native::<8, 65>(as_uint(&x[0]))
                    .words()
                    .to_vec(),
            ]
        });
        let w = c.reference(&[]);
        assert_eq!(c.evaluate(signed.untyped(), &w), [u64::MAX - 127, 1]);
        assert_eq!(c.evaluate(unsigned.untyped(), &w), [0x80, 0]);
    }

    #[test]
    #[should_panic(expected = "foreign component handle")]
    fn identity_narrowing_checks_the_builder_too() {
        let x = Builder::new(&(), &[]).literal::<8>(1);
        x.checked_narrow::<8>(&mut Builder::new(&(), &[]));
    }
}
