//! A complete word-functional PCS proof, with public-map and padding checks.
use rcs::word_chiplets::{matrix::*, tiling::*, word_opening};
use rcs::{Digest, E, K};
use serde_json::json;

fn main() -> Result<(), Box<dyn std::error::Error>> {
    parallel::set_num_threads(4);
    parallel::init();
    let id = ChipletId(1);
    let unused = ChipletId(2);
    let registry = Registry::new(vec![
        Signature { id, ports: 2 },
        Signature {
            id: unused,
            ports: 1,
        },
    ])?;
    let c = ComponentImages {
        matrix: ComponentMatrix {
            witness_words: 2,
            rows: vec![
                AffineWord::new(
                    7,
                    [WordTerm {
                        column: 0,
                        coefficient: 1 << 63,
                    }],
                ),
                AffineWord::column(1),
                AffineWord::new(
                    11,
                    [WordTerm {
                        column: 1,
                        coefficient: 31,
                    }],
                ),
                AffineWord::column(0),
            ],
        },
        invocations: vec![
            Invocation {
                chiplet: id,
                image_rows: vec![0, 1],
            },
            Invocation {
                chiplet: id,
                image_rows: vec![2, 3],
            },
        ],
    };
    let components = [c.clone(), c];
    let counts = [3, 0];
    let layout = SecondaryLayout::compile(&registry, &components, &counts)?;
    let frames = vec![vec![vec![u64::MAX, 17], vec![19, 23], vec![29, 31]], vec![]];
    let dense = layout.materialize(&frames)?;
    let weights: Vec<DenseWeights> = dense
        .iter()
        .map(|d| DenseWeights {
            id: d.id,
            ports: d
                .ports
                .iter()
                .enumerate()
                .map(|(p, port)| {
                    port.iter()
                        .enumerate()
                        .map(|(i, _)| E::new((i + 3 * p + 1) as u64, (5 * i + p + 7) as u64))
                        .collect()
                })
                .collect(),
        })
        .collect();
    let image_weights = layout.pullback(&weights)?;
    let target: E = dense
        .iter()
        .zip(&weights)
        .flat_map(|(d, w)| d.ports.iter().zip(&w.ports))
        .flat_map(|(d, w)| d.iter().zip(w))
        .map(|(&d, &w)| w * K(d))
        .sum();
    let mut compact_words = Vec::new();
    let mut compact_weights = Vec::new();
    let mut constant = E::ZERO;
    for (i, component) in components.iter().enumerate() {
        for (instance, frame) in frames[i].iter().enumerate() {
            let row_weights: Vec<_> = image_weights[i].iter().map(|row| row[instance]).collect();
            let pull = component.matrix.pullback(&row_weights)?;
            constant += pull.constant;
            compact_words.extend_from_slice(frame);
            compact_weights.extend(pull.words);
        }
    }
    let linear_target = target + constant;
    assert_eq!(
        linear_target,
        compact_words
            .iter()
            .zip(&compact_weights)
            .map(|(&w, &a)| a * K(w))
            .sum()
    );
    let domain = Digest([0x73; 32]);
    let started = std::time::Instant::now();
    let proof = word_opening::prove(domain, &compact_weights, linear_target, &compact_words)?;
    let prove_ms = started.elapsed().as_secs_f64() * 1000.;
    let started = std::time::Instant::now();
    assert!(word_opening::verify(
        domain,
        &compact_weights,
        linear_target,
        &proof
    ));
    let verify_ms = started.elapsed().as_secs_f64() * 1000.;
    assert!(!word_opening::verify(
        domain,
        &compact_weights,
        linear_target + E::ONE,
        &proof
    ));
    assert!(!word_opening::verify(
        Digest([0x74; 32]),
        &compact_weights,
        linear_target,
        &proof
    ));
    let mut wrong_weights = compact_weights.clone();
    wrong_weights[0] += E::ONE;
    assert!(!word_opening::verify(
        domain,
        &wrong_weights,
        linear_target,
        &proof
    ));
    let mut wrong_words = compact_words.clone();
    wrong_words[0] ^= 1;
    let wrong_proof = word_opening::prove(domain, &compact_weights, linear_target, &wrong_words)?;
    assert!(!word_opening::verify(
        domain,
        &compact_weights,
        linear_target,
        &wrong_proof
    ));
    let mut extra = proof.clone();
    extra.push(0);
    assert!(!word_opening::verify(
        domain,
        &compact_weights,
        linear_target,
        &extra
    ));
    // Public padding is zero. A claim altered only on a padding cell has no
    // primary preimage and must fail the same opening target.
    let padding_weight = weights[0].ports[0][6];
    assert_ne!(padding_weight, E::ZERO);
    assert!(!word_opening::verify(
        domain,
        &compact_weights,
        linear_target + padding_weight,
        &proof
    ));
    println!(
        "{}",
        json!({"scope":"complete proof of word-linear transport only; chiplet relations not yet proved",
        "committed_words":compact_words.len(),"dense_live_invocations":layout.shapes()[0].live_instances,
        "dense_padded_invocations":layout.shapes()[0].padded_instances,"unvisited_chiplet_zero":dense[1].ports==vec![vec![0]],
        "proof_bytes":proof.len(),"prove_ms":prove_ms,"verify_ms":verify_ms,"accepted":true,
        "wrong_target_domain_weight_witness_padding_and_trailing_bytes_rejected":true})
    );
    Ok(())
}
