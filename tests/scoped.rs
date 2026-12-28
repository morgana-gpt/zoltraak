use rcs::dsl::build::{
    AffineUN, Builder, Config, Image, component, component_registry, scoped, vspark::IMAGES,
};
use rcs::vspark::{Matrix, Term};

fn read_pair<C: Config>(b: &mut Builder<C>, start: usize) -> [AffineUN; 2] {
    [
        b.to_wtns(b.unconstr_input(start)),
        b.to_wtns(b.unconstr_input(start + 1)),
    ]
}

#[scoped]
fn swap<C: Config>(builder: &mut Builder<C>, start: usize) {
    let [x, y] = read_pair(builder, start);
    builder.left(&[y, x]);
}

#[scoped]
fn block(b: &mut Builder, start: usize) {
    swap(b, start);
    swap(b, start + 2);
}

#[component(unconstr_inputs = [64,64,64,64,64,64,64,64])]
fn repeated(b: &mut Builder) {
    block(b, 0);
    block(b, 4);
}

fn children(m: &Matrix) -> &[Term] {
    let Matrix::Sum { terms, .. } = m else {
        panic!("expected a sum")
    };
    terms
}

#[test]
fn repeated_helpers_share_relative_submatrices() {
    let built = component_registry!(repeated)
        .target(repeated::ID)
        .build(&())
        .unwrap();
    let c = &built.components[0];
    let scopes = c.scopes();
    assert_eq!(
        scopes.iter().map(|s| (s.id, s.parent)).collect::<Vec<_>>(),
        [(1, 0), (2, 1), (3, 1), (4, 0), (5, 4), (6, 4)]
    );
    assert!(scopes[0].helper.ends_with("::block"));
    assert!(scopes[1].helper.ends_with("::swap"));
    assert_eq!(scopes[0].helper, scopes[3].helper);
    let nested = built.lower_vspark();
    let flat = built.lower_vspark_flat();
    let d = &nested.dictionary;
    let root = children(d.get(nested.components[0].left.matrix()));
    for (terms, stride) in [(root, 256), (children(d.get(root[0].matrix)), 128)] {
        assert_eq!(terms.len(), 2);
        assert_eq!(terms[0].matrix, terms[1].matrix);
        assert_eq!(d.get(terms[0].matrix).dimensions(), (stride, stride));
        assert_eq!((terms[0].source, terms[0].target), (0, 0));
        assert_eq!((terms[1].source, terms[1].target), (stride, stride));
    }
    let w = [1, 2, 3, 4, 5, 6, 7, 8];
    assert_eq!(
        nested.evaluate(0, Image::Left, &w),
        [2, 1, 4, 3, 6, 5, 8, 7]
    );
    for image in IMAGES {
        assert_eq!(nested.evaluate(0, image, &w), flat.evaluate(0, image, &w));
        assert_eq!(
            nested.evaluate(0, image, &w),
            c.declaration().evaluate(image, &w)
        );
    }
}

#[scoped]
fn maybe_lane(b: &mut Builder, index: Option<usize>) -> Option<AffineUN> {
    let i = index?;
    if i == 0 {
        return Some(b.to_wtns(b.unconstr_input(i)));
    }
    Some(b.to_wtns(b.unconstr_input(i)))
}

#[scoped]
fn narrow(b: &mut Builder) {
    assert!(maybe_lane(b, None).is_none());
    let x = maybe_lane(b, Some(0)).unwrap();
    let y = maybe_lane(b, Some(1)).unwrap();
    b.left(&[x, y]);
    b.right(&[y, x]);
}

#[component(unconstr_inputs = [3,4,8])]
fn packed(b: &mut Builder) {
    narrow(b);
    let z = b.to_wtns(b.unconstr_input(2));
    let x = b.to_wtns(b.unconstr_input(0));
    b.left(&[z]);
    b.assert_and(x, x, x);
}

#[test]
fn unequal_depth_subword_paths_and_early_returns() {
    let built = component_registry!(packed)
        .target(packed::ID)
        .build(&())
        .unwrap();
    let c = &built.components[0];
    assert_eq!(
        c.scopes().iter().map(|s| s.parent).collect::<Vec<_>>(),
        [0, 1, 1, 1]
    );
    let w = c.reference(&[&[5], &[10], &[0x37]]);
    assert_eq!(w, [0x37a5]);
    let nested = built.lower_vspark();
    let flat = built.lower_vspark_flat();
    // The user's [x:3, y:4] and [y:4, x:3] orders are distinct.
    assert_eq!(
        nested.evaluate(0, Image::Left, &w),
        [5 | (10 << 3) | (0x37 << 7)]
    );
    assert_eq!(nested.evaluate(0, Image::Right, &w), [0x5a]);
    for image in IMAGES {
        let map = nested.components[0].map(image);
        let baseline = flat.components[0].map(image);
        assert_eq!(
            nested.dictionary.expand(map.matrix()),
            flat.dictionary.expand(baseline.matrix())
        );
        assert_eq!(
            nested.evaluate(0, image, &w),
            c.declaration().evaluate(image, &w)
        );
    }
}

#[scoped]
fn field_lane(b: &mut Builder, i: usize, external: AffineUN) {
    let x = b.to_wtns(b.unconstr_input(i));
    let scaled = b.field_scale(x, rcs::E::new(3, 5));
    let product = b.field_mul(scaled, external);
    b.assert_and(product, product, product);
    b.left(&[product, external]);
    b.right(&[x]);
}

#[component(unconstr_inputs = [128,128,128])]
fn with_external(b: &mut Builder) {
    let outside = b.to_wtns(b.unconstr_input(0));
    field_lane(b, 1, outside);
    field_lane(b, 2, outside);
}

#[test]
fn scoped_products_read_their_parent_and_share_all_five_layouts() {
    let built = component_registry!(with_external)
        .target(with_external::ID)
        .build(&())
        .unwrap();
    let c = &built.components[0];
    let w = c.reference(&[&[7, 11], &[13, 17], &[19, 23]]);
    assert!(c.satisfies(&w));
    let nested = built.lower_vspark();
    let flat = built.lower_vspark_flat();
    for image in IMAGES {
        let actual = nested.components[0].map(image);
        let baseline = flat.components[0].map(image);
        assert_eq!(
            nested.dictionary.expand(actual.matrix()),
            flat.dictionary.expand(baseline.matrix())
        );
        assert_eq!(
            nested.evaluate(0, image, &w),
            c.declaration().evaluate(image, &w)
        );
    }
}

// No helper scopes. The 512-bit prefix has exactly the same linear map as
// repeated(), with a partial final word forcing a non-square subdivision.
#[component(unconstr_inputs = [64,64,64,64,64,64,64,64,17])]
fn automatic(b: &mut Builder) {
    for i in (0..8).step_by(2) {
        let [x, y] = read_pair(b, i);
        b.left(&[y, x]);
    }
    let tail = b.to_wtns(b.unconstr_input(8));
    b.right(&[tail]);
}

#[test]
fn unscoped_regions_share_recursive_definitions_across_components() {
    let built = component_registry!(automatic = 0, repeated = 1)
        .target(automatic::ID)
        .build(&())
        .unwrap();
    assert!(built.components[0].scopes().is_empty());
    let maps = built.lower_vspark();
    let d = &maps.dictionary;
    let full = maps.components[0].left.matrix();
    assert_eq!(d.get(full).dimensions(), (512, 544));
    let [prefix] = children(d.get(full)) else {
        panic!("unexpected empty margin placement")
    };
    assert_eq!(prefix.matrix, maps.components[1].left.matrix());
    let halves = children(d.get(prefix.matrix));
    assert_eq!(halves.len(), 2);
    assert_eq!(halves[0].matrix, halves[1].matrix);
    let swaps = children(d.get(halves[0].matrix));
    assert_eq!(swaps.len(), 2);
    assert_eq!(swaps[0].matrix, swaps[1].matrix);
    let w = [1, 2, 3, 4, 5, 6, 7, 8, 0xaabb];
    assert_eq!(maps.evaluate(0, Image::Left, &w), [2, 1, 4, 3, 6, 5, 8, 7]);
    assert_eq!(maps.evaluate(0, Image::Right, &w), [0xaabb]);
    for baseline in [built.lower_vspark_flat(), built.lower_vspark_scoped()] {
        for image in IMAGES {
            assert_eq!(baseline.evaluate(0, image, &w), maps.evaluate(0, image, &w));
        }
    }
}

#[component(unconstr_inputs = [64; 128])]
fn many_swaps(b: &mut Builder) {
    for i in (0..128).step_by(2) {
        let [x, y] = read_pair(b, i);
        b.left(&[y, x]);
    }
}

#[test]
fn automatic_repetition_needs_only_two_placements_per_level() {
    let built = component_registry!(many_swaps)
        .target(many_swaps::ID)
        .build(&())
        .unwrap();
    let maps = built.lower_vspark();
    let flat = built.lower_vspark_flat();
    let stats = maps.stats();
    assert_eq!(stats.depth, 7);
    assert_eq!(stats.placements, 14);
    assert_eq!(flat.stats().placements, 128);
    assert!(stats.dictionary_bytes < flat.stats().dictionary_bytes);
    let input: Vec<_> = (0..128).collect();
    let expected: Vec<_> = (0..128).map(|i| i ^ 1).collect();
    assert_eq!(maps.evaluate(0, Image::Left, &input), expected);
    assert_eq!(flat.evaluate(0, Image::Left, &input), expected);
}
