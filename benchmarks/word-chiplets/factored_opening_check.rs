//! Algebraic geometry checks and complete authenticated factored openings.
use rcs::{
    Digest, E, K,
    word_chiplets::{
        bit_bridge::RingMap,
        dyadic::WordLayout,
        factored::ImageTerm,
        functional::Rank1Term,
        matrix::{AffineWord, ComponentMatrix, WordTerm},
        tiling::{ChipletId, ComponentImages, Invocation, Registry, Signature},
        word_opening::{WordProverSession, WordVerifierSession},
    },
};

fn scalar(seed: usize) -> E {
    E::new(
        (seed as u64 + 1).wrapping_mul(0x9e3779b97f4a7c15),
        (seed as u64 + 3).wrapping_mul(0xd1b54a32d192ed03),
    )
}
fn component(width: u32) -> ComponentImages {
    ComponentImages {
        matrix: ComponentMatrix {
            witness_words: width,
            rows: vec![
                AffineWord::new(
                    17,
                    [
                        WordTerm {
                            column: 0,
                            coefficient: 1 << 63,
                        },
                        WordTerm {
                            column: width - 1,
                            coefficient: 3,
                        },
                    ],
                ),
                AffineWord::new(
                    19,
                    [WordTerm {
                        column: width - 2,
                        coefficient: 0xabcdef0123456789,
                    }],
                ),
                AffineWord::column(width - 1),
            ],
        },
        invocations: vec![
            Invocation {
                chiplet: ChipletId(7),
                image_rows: vec![0, 1],
            },
            Invocation {
                chiplet: ChipletId(11),
                image_rows: vec![2],
            },
        ],
    }
}
fn main() -> Result<(), Box<dyn std::error::Error>> {
    parallel::set_num_threads(4);
    parallel::init();
    let registry = Registry::new(vec![
        Signature {
            id: ChipletId(7),
            ports: 2,
        },
        Signature {
            id: ChipletId(11),
            ports: 1,
        },
        Signature {
            id: ChipletId(19),
            ports: 1,
        },
    ])?;
    let map = RingMap::from_challenges(std::array::from_fn(|i| scalar(i + 1)));
    let mut positive = 0;
    let mut negative = 0;
    for counts in [[3u32, 65u32], [65, 3], [0, 3], [0, 0]] {
        let components = [component(3), component(5)];
        let layout = WordLayout::compile(&registry, &components, &counts)?;
        let frames = [3usize, 5]
            .into_iter()
            .zip(counts)
            .map(|(width, count)| {
                (0..count as usize)
                    .map(|visit| {
                        (0..width)
                            .map(|word| scalar(visit * 17 + word).c0)
                            .collect()
                    })
                    .collect()
            })
            .collect::<Vec<Vec<Vec<u64>>>>();
        let packed = layout.pack_primary(&frames)?;
        let stack_log = packed.len().max(1).next_power_of_two().ilog2() as usize + 2;
        let mut terms = vec![];
        let mut expanded = vec![];
        for shape in layout.shapes() {
            let bits = shape.padded_instances.ilog2() as usize + 1;
            let point = (0..bits).map(|i| scalar(i + 37)).collect::<Vec<_>>();
            for port in 0..shape.signature.ports {
                let scale = scalar(55 + usize::from(port));
                if shape.signature.id == ChipletId(7) {
                    let functional = map
                        .word_functional(point.clone(), scalar(69 + usize::from(port)))
                        .unwrap();
                    let mut frobenius = point.clone();
                    for &coefficient in functional.coefficients() {
                        expanded.push(Rank1Term {
                            chiplet: shape.signature.id,
                            port,
                            scale: scale * coefficient,
                            point: frobenius.clone(),
                        });
                        for r in &mut frobenius {
                            *r = *r * *r;
                        }
                    }
                    terms.push(ImageTerm::Additive {
                        chiplet: shape.signature.id,
                        port,
                        scale,
                        functional,
                    });
                } else {
                    let term = Rank1Term {
                        chiplet: shape.signature.id,
                        port,
                        scale,
                        point: point.clone(),
                    };
                    terms.push(ImageTerm::Point(term.clone()));
                    expanded.push(term);
                }
            }
        }
        let factored = layout.factored_pullback(&terms, stack_log)?;
        let dense = layout.materialize_functional(&expanded)?;
        let pulled = layout.pullback_to_primary(&dense)?;
        assert_eq!(factored.constant, pulled.constant);
        for seed in [97, 113] {
            let point = (0..stack_log).map(|i| scalar(i + seed)).collect::<Vec<_>>();
            assert_eq!(
                factored.evaluate(&point)?,
                layout.evaluate_pullback(&expanded, &point)?.0
            );
            positive += 1;
        }
        for (address, &weight) in pulled.words.iter().enumerate() {
            let point = (0..stack_log)
                .map(|i| {
                    if address >> i & 1 == 1 {
                        E::ONE
                    } else {
                        E::ZERO
                    }
                })
                .collect::<Vec<_>>();
            assert_eq!(factored.evaluate(&point)?, weight);
            positive += 1;
        }
        for term in &factored.additive {
            for index in [0, 1, 63, 64, 127] {
                let mut power = if index < 64 {
                    E::new(1u64 << index, 0)
                } else {
                    E::new(0, 1u64 << (index - 64))
                };
                let mut value = E::ZERO;
                for &coefficient in &term.coefficients {
                    value += coefficient * power;
                    power = power * power;
                }
                assert_eq!(value, term.coordinate_images[index]);
                positive += 1;
            }
        }
        let target: E = pulled
            .words
            .iter()
            .zip(&packed)
            .map(|(&w, &v)| w * K(v))
            .sum();
        let words = if packed.is_empty() { vec![0] } else { packed };
        let stack_log = (words.len().next_power_of_two().ilog2() as usize)
            .max(leanvm_verifier::MIN_STACKED_LOG);
        let factored = layout.factored_pullback(&terms, stack_log)?;
        let domain = Digest([71; 32]);
        let context = Digest([19; 32]);
        let (proof, profile) = WordProverSession::new(domain, context, &words)?
            .finish_factored_profiled(&factored, target)?;
        assert_eq!(profile.sumcheck_rounds, 0);
        assert_eq!(profile.sumcheck_table_capacity_bytes, 0);
        assert!(
            WordVerifierSession::new(domain, context, words.len(), &proof)
                .unwrap()
                .finish_factored(&factored, target)
        );
        positive += 1;
        let coefficients = if pulled.words.is_empty() {
            vec![E::ZERO]
        } else {
            pulled.words.clone()
        };
        let (identity_proof, identity_profile) = WordProverSession::new(domain, context, &words)?
            .finish_identity_profiled(
            &factored,
            &coefficients,
            target,
        )?;
        assert_eq!(
            identity_proof, proof,
            "identity basis changed the opening proof"
        );
        assert_eq!(identity_profile.pcs_basis_kind, "identity");
        assert!(
            WordVerifierSession::new(domain, context, words.len(), &identity_proof)
                .unwrap()
                .finish_factored(&factored, target)
        );
        positive += 2;
        let (identity_bad, _) = WordProverSession::new(domain, context, &words)?
            .finish_identity_profiled(&factored, &coefficients, target + E::ONE)?;
        assert!(
            !WordVerifierSession::new(domain, context, words.len(), &identity_bad)
                .unwrap()
                .finish_factored(&factored, target + E::ONE)
        );
        negative += 1;
        if counts != [0, 0] {
            let mut false_coefficients = coefficients.clone();
            false_coefficients[0] += E::ONE;
            let false_target = target + E::from(K(words[0]));
            let (forged, _) = WordProverSession::new(domain, context, &words)?
                .finish_identity_profiled(&factored, &false_coefficients, false_target)?;
            assert!(
                !WordVerifierSession::new(domain, context, words.len(), &forged)
                    .unwrap()
                    .finish_factored(&factored, false_target)
            );
            negative += 1;
        }
        assert!(
            !WordVerifierSession::new(domain, context, words.len(), &proof)
                .unwrap()
                .finish_factored(&factored, target + E::ONE)
        );
        negative += 1;
        let (bad, _) = WordProverSession::new(domain, context, &words)?
            .finish_factored_profiled(&factored, target + E::ONE)?;
        assert!(
            !WordVerifierSession::new(domain, context, words.len(), &bad)
                .unwrap()
                .finish_factored(&factored, target + E::ONE)
        );
        negative += 1;
        let mut trailing = proof.clone();
        trailing.push(0);
        assert!(
            !WordVerifierSession::new(domain, context, words.len(), &trailing)
                .unwrap()
                .finish_factored(&factored, target)
        );
        negative += 1;
        let mut changed = factored.clone();
        if let Some(term) = changed.points.first_mut() {
            term.scale += E::ONE;
        } else {
            changed
                .points
                .push(rcs::word_chiplets::factored::ScaledPoint {
                    point: vec![E::ZERO; stack_log],
                    scale: E::ONE,
                });
        }
        // The empty witness is zero, so its coefficient change has no claim effect.
        if counts != [0, 0] {
            assert!(
                !WordVerifierSession::new(domain, context, words.len(), &proof)
                    .unwrap()
                    .finish_factored(&changed, target)
            );
            negative += 1;
        }
    }
    println!(
        "{}",
        serde_json::json!({"mathematical_and_full_checks":positive,"rejected_forgery_controls":negative})
    );
    Ok(())
}
