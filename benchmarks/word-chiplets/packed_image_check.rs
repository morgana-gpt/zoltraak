//! Exact M/T2 image equivalence against the existing frame evaluator.
//! This checks public routing/data generation, not chiplet semantics or a proof.
use rcs::word_chiplets::{
    dyadic::WordLayout,
    matrix::{AffineWord, ComponentMatrix, WordTerm},
    tiling::{ChipletId, ComponentImages, Invocation, Registry, Signature},
};
use serde_json::json;

fn expression(kind: usize, width: u32, salt: u64) -> AffineWord {
    let (constant, terms): (u64, Vec<(u32, u64)>) = match kind % 9 {
        0 => (0, vec![]),
        1 => (0xfedc_ba98_7654_3210 ^ salt, vec![]),
        2 => (0, vec![(0, 1)]),
        3 => (salt, vec![(1, 1)]),
        4 => (0, vec![(0, 1), (6, 1)]),
        5 => (salt, vec![(0, 1), (2, 1), (5, 1)]),
        6 => (salt, vec![(0, 1), (1, 1), (4, 1), (6, 1)]),
        7 => (
            salt,
            vec![(0, 3), (1, 1), (2, 0x8000_0000_0000_0000), (3, 7), (4, 1)],
        ),
        _ => (salt, vec![(6, 0x1234_5678_9abc_def0)]),
    };
    AffineWord::new(
        constant,
        terms.into_iter().filter_map(|(column, coefficient)| {
            (column < width).then_some(WordTerm {
                column,
                coefficient,
            })
        }),
    )
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    parallel::set_num_threads(4);
    parallel::init();
    let registry = Registry::new(vec![
        Signature {
            id: ChipletId(61),
            ports: 9,
        },
        Signature {
            id: ChipletId(62),
            ports: 9,
        },
        Signature {
            id: ChipletId(63),
            ports: 1,
        },
    ])?;
    let widths = [7, 0, 11];
    let components: Vec<_> = widths
        .iter()
        .enumerate()
        .map(|(component, &width)| ComponentImages {
            matrix: ComponentMatrix {
                witness_words: width,
                rows: (0..18)
                    .map(|kind| expression(kind, width, 13 + component as u64 + kind as u64))
                    .collect(),
            },
            invocations: vec![
                Invocation {
                    chiplet: ChipletId(61),
                    image_rows: (0..9).rev().collect(),
                },
                Invocation {
                    chiplet: ChipletId(62),
                    image_rows: (9..18).collect(),
                },
            ],
        })
        .collect();
    let mut cases = vec![];
    for counts in [
        [0, 0, 0],
        [1, 3, 5],
        [31, 65, 127],
        [16383, 16384, 16385],
        [65535, 65536, 65537],
        [65537, 0, 3],
        [131073, 7, 1],
    ] {
        let frames: Vec<Vec<Vec<u64>>> = widths
            .iter()
            .zip(counts)
            .enumerate()
            .map(|(component, (&width, count))| {
                (0..count)
                    .map(|visit| {
                        (0..width)
                            .map(|word| {
                                (u64::from(visit) + 1).wrapping_mul(0x9e37_79b9_7f4a_7c15)
                                    ^ u64::from(word).wrapping_mul(0xd1b5_4a32_d192_ed03)
                                    ^ component as u64
                            })
                            .collect()
                    })
                    .collect()
            })
            .collect();
        let layout = WordLayout::compile(&registry, &components, &counts)?;
        let primary = layout.pack_primary(&frames)?;
        let expected = layout.materialize(&frames)?;
        let actual = layout.materialize_from_primary(&primary)?;
        assert_eq!(actual, expected, "image mismatch for counts {counts:?}");
        let mut oversized = primary.clone();
        oversized.push(0);
        assert!(layout.materialize_from_primary(&oversized).is_err());
        if !primary.is_empty() {
            assert!(
                layout
                    .materialize_from_primary(&primary[..primary.len() - 1])
                    .is_err()
            );
        }
        cases.push(json!({
            "counts": counts,
            "primary_words": primary.len(),
            "image_words": actual.iter().flat_map(|image| &image.ports).map(Vec::len).sum::<usize>(),
            "exact_match": true,
            "oversized_rejected": true,
            "undersized_rejected": !primary.is_empty(),
        }));
    }
    println!(
        "{}",
        serde_json::to_string_pretty(&json!({
            "scope": "packed-primary affine images equal frame-evaluated images, including zero padding",
            "cases": cases,
            "source_rows": ["zero", "constant", "identity", "affine identity", "two-input XOR", "three-input XOR", "four terms", "five mixed field terms", "nonunit coefficient"],
            "unused_chiplet_padding_checked": true,
            "zero_width_component_checked": true,
            "parallel_tile_boundaries_checked": true,
        }))?
    );
    Ok(())
}
