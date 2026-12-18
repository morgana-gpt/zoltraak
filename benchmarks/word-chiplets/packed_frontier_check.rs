//! Complete transport proofs for long original Phi points and mixed terms.
//! No opcode relation is claimed by this deliberately generic two-port plan.
use rcs::{
    Digest, E, K,
    word_chiplets::{
        bit_bridge::{self, RingMap},
        dyadic::WordLayout,
        factored::ImageTerm,
        functional::Rank1Term,
        matrix::{AffineWord, ComponentMatrix},
        staged,
        tiling::{ChipletId, ComponentImages, Invocation, Registry, Signature},
        word_opening::{WordProverSession, WordVerifierSession},
    },
};
use serde_json::json;
use std::path::PathBuf;
type Outcome<T> = Result<T, Box<dyn std::error::Error>>;
const ID: ChipletId = ChipletId(61);
const DOMAIN: Digest = Digest([0xc7; 32]);
pub(crate) fn value(seed: u64) -> E {
    E::new(
        seed.wrapping_mul(0x9e3779b97f4a7c15),
        seed.wrapping_mul(0xd1b54a32d192ed03),
    )
}
fn eq(point: &[E], index: usize) -> E {
    point.iter().enumerate().fold(E::ONE, |a, (bit, &r)| {
        a * if index >> bit & 1 == 0 { E::ONE + r } else { r }
    })
}
pub(crate) fn setup(
    n: usize,
) -> (
    Registry,
    Vec<ComponentImages>,
    Vec<u32>,
    Vec<Vec<Vec<u64>>>,
    Vec<Vec<E>>,
) {
    let registry = Registry::new(vec![Signature { id: ID, ports: 2 }]).unwrap();
    let components = vec![ComponentImages {
        matrix: ComponentMatrix {
            witness_words: 2,
            rows: vec![AffineWord::column(0), AffineWord::column(1)],
        },
        invocations: vec![Invocation {
            chiplet: ID,
            image_rows: vec![0, 1],
        }],
    }];
    let frames = vec![
        (0..n)
            .map(|i| {
                let a = (i as u64 + 1).wrapping_mul(0xfedcba9876543211);
                vec![a, a.rotate_left(23) ^ 0x8000000000000001]
            })
            .collect(),
    ];
    let bits = n.max(1).next_power_of_two().ilog2() as usize;
    let a: Vec<_> = (0..bits + 3).map(|i| value(13 + i as u64)).collect();
    let b: Vec<_> = (0..bits + 2).map(|i| value(61 + i as u64)).collect();
    let mut c = a.clone();
    c[0] += value(133);
    let mut d = a.clone();
    d[0] += value(171);
    (
        registry,
        components,
        vec![n as u32],
        frames,
        vec![a, b, c, d],
    )
}
pub(crate) fn target_and_terms(
    n: usize,
    points: &[Vec<E>],
    raw: &[[E; 64]; 3],
    point_value: E,
    map: &RingMap,
    batches: [E; 4],
) -> (E, Vec<ImageTerm>) {
    let input = [value(201), value(211), value(223)];
    let mut target = batches[3] * point_value;
    let mut terms = vec![];
    for i in 0..3 {
        let slices = raw[i].map(|x| input[i] * x);
        target += batches[i] * map.target(&slices);
        if n != 0 {
            terms.push(ImageTerm::Additive {
                chiplet: ID,
                port: if i == 1 { 1 } else { 0 },
                scale: batches[i],
                functional: map.word_functional(points[i].clone(), input[i]).unwrap(),
            });
        }
    }
    if n != 0 {
        terms.push(ImageTerm::Point(Rank1Term {
            chiplet: ID,
            port: 0,
            scale: batches[3],
            point: points[3].clone(),
        }));
    }
    (target, terms)
}
fn prove(n: usize, corruption: u8) -> Outcome<Vec<u8>> {
    let (registry, components, counts, frames, points) = setup(n);
    let layout = WordLayout::compile(&registry, &components, &counts)?;
    let mut words = layout.pack_primary(&frames)?;
    if words.is_empty() {
        words.push(0);
    }
    let dense = layout.materialize(&frames)?;
    let context = Digest([n as u8; 32]);
    let mut session = WordProverSession::new(DOMAIN, context, &words)?;
    let ports = [
        frames[0].iter().map(|r| r[0]).collect::<Vec<_>>(),
        frames[0].iter().map(|r| r[1]).collect::<Vec<_>>(),
    ];
    let mut raw = std::array::from_fn::<_, 3, _>(|i| {
        bit_bridge::slice_claims(&ports[usize::from(i == 1)], &points[i]).unwrap()
    });
    let mut point_value: E = ports[0]
        .iter()
        .enumerate()
        .map(|(i, &word)| eq(&points[3], i) * K(word))
        .sum();
    if corruption == 1 {
        raw[0][0] += E::ONE;
    }
    if corruption == 2 {
        point_value += E::ONE;
    }
    let t = session.transcript_mut();
    for slices in &raw {
        t.add_scalars(&slices.map(|x| primitives::field::F128::new(x.c0, x.c1)));
    }
    t.add_scalar(primitives::field::F128::new(point_value.c0, point_value.c1));
    t.grind(leanvm_verifier::BATCH_GRINDING_BITS);
    let map = RingMap::from_challenges(std::array::from_fn(|_| {
        let x = t.sample();
        E::new(x.c0, x.c1)
    }));
    let batches = std::array::from_fn(|_| {
        let x = t.sample();
        E::new(x.c0, x.c1)
    });
    let (target, terms) = target_and_terms(n, &points, &raw, point_value, &map, batches);
    #[cfg(packed_first_api)]
    let (point, _) = staged::prove(
        &layout,
        &frames,
        words,
        dense,
        &terms,
        target,
        session.transcript_mut(),
    )?;
    #[cfg(not(packed_first_api))]
    let (point, _) = staged::prove(
        &layout,
        &frames,
        words,
        dense,
        &terms,
        session.transcript_mut(),
    )?;
    Ok(session.finish_point_profiled(&point.point, point.value)?.0)
}
fn verify(n: usize, proof: &[u8]) -> bool {
    fn checked(n: usize, proof: &[u8]) -> Option<()> {
        let (registry, components, counts, _, points) = setup(n);
        let layout = WordLayout::compile(&registry, &components, &counts).ok()?;
        let mut session =
            WordVerifierSession::new(DOMAIN, Digest([n as u8; 32]), (2 * n).max(1), proof)?;
        let t = session.transcript_mut();
        let mut raw = [[E::ZERO; 64]; 3];
        for slices in &mut raw {
            slices.copy_from_slice(&t.next_scalars(64).ok()?);
        }
        let point_value = t.next_scalar().ok()?;
        t.grind_check(leanvm_verifier::BATCH_GRINDING_BITS).ok()?;
        let map = RingMap::from_challenges(t.samples(16).try_into().ok()?);
        let batches = t.samples(4).try_into().ok()?;
        let (target, terms) = target_and_terms(n, &points, &raw, point_value, &map, batches);
        let point = staged::read(&layout, &terms, target, session.transcript_mut()).ok()?;
        session
            .finish_point(&point.point, point.value)
            .then_some(())
    }
    checked(n, proof).is_some()
}
fn main() -> Outcome<()> {
    let output = PathBuf::from(std::env::args().nth(1).ok_or("FRESH_OUTPUT")?);
    if output.exists() {
        return Err("output must be fresh".into());
    }
    std::fs::create_dir_all(&output)?;
    parallel::set_num_threads(4);
    parallel::init();
    assert_eq!(rayon::current_num_threads(), 4);
    let mut valid = 0;
    let mut rejected = 0;
    for n in [0, 1, 3, 63, 64, 65, 127, 129] {
        let proof = prove(n, 0)?;
        assert!(verify(n, &proof), "long selector count {n}");
        std::fs::write(output.join(format!("n{n}.proof")), &proof)?;
        valid += 1;
        let mut trailing = proof.clone();
        trailing.push(0);
        assert!(!verify(n, &trailing));
        rejected += 1;
        for corruption in [1, 2] {
            let bad = prove(n, corruption)?;
            assert!(!verify(n, &bad), "false linear claim {n}/{corruption}");
            rejected += 1;
        }
    }
    let report = json!({"scope":"complete transport-only proofs with original Phi points wider than live counts; no opcode semantics","valid":valid,"false_claim_and_trailing_rejections":rejected,"shared_suffix_different_first_coordinates":true,"native_and_Phi_terms_on_same_port":true,"distinct_query_suffixes":true,"high_selector_factors_inside_Phi":true});
    std::fs::write(
        output.join("report.json"),
        serde_json::to_vec_pretty(&report)?,
    )?;
    println!("{report}");
    Ok(())
}
