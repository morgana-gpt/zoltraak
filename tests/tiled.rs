#![cfg(feature = "prover")]
use rcs::{
    Statement,
    verifier::{self, Profile, pack_frames},
};

// The older callable components in these fixtures receive [0, 0, ...payload].
fn entry_statement(n: Vec<u32>, public_input: Vec<u64>) -> Statement {
    Statement {
        counts: n,
        left: vec![[vec![0, 0], public_input].concat()],
        right: vec![],
        log_inv_rate: 1,
    }
}

#[test]
fn public_tuples_balance_both_sides_without_a_call_convention() {
    use rcs::description::{FieldAffine, Relation, WordSource::Witness};
    let source = rcs::Program {
        version: rcs::PROTOCOL_VERSION,
        entry: 0,
        components: vec![rcs::Component {
            witness_words: 2,
            relation: Relation::FieldR1cs {
                rows: vec![std::array::from_fn(|_| FieldAffine::default())],
            },
            left: vec![vec![Witness(0)]],
            right: vec![vec![Witness(1)]],
        }],
    };
    let program = verifier::Program::from_rcs(&source, Profile::default()).unwrap();
    assert_eq!(program.tuple_words, 1);
    let key = verifier::Verifier::naive(program).unwrap();
    let (header, words) = pack_frames(key.program(), &[vec![vec![17, 23]]]).unwrap();
    let mut st = Statement {
        counts: vec![1],
        left: vec![vec![23], vec![5], vec![5]],
        right: vec![vec![5], vec![17], vec![5]],
        log_inv_rate: 1,
    };
    let proof = key.prove(&st, &header, &words).unwrap();
    key.verify(&st, &header, &proof).unwrap();

    // Reordering preserves the multiset but changes the statement transcript.
    st.left.swap(0, 1);
    assert!(key.verify(&st, &header, &proof).is_err());
    let reordered = key.prove(&st, &header, &words).unwrap();
    key.verify(&st, &header, &reordered).unwrap();

    // Check multiplicity with a fresh proof of the changed statement.
    st.right.pop();
    let missing = key.prove(&st, &header, &words).unwrap();
    assert!(key.verify(&st, &header, &missing).is_err());
    for left in [true, false] {
        let mut long = st.clone();
        let side = if left {
            &mut long.left
        } else {
            &mut long.right
        };
        side[0].push(0);
        assert!(matches!(
            key.verify(&long, &header, &proof),
            Err(rcs::Error::Statement("tiled public tuple width"))
        ));
    }

    // Equal internal tuples need no public contribution.
    st.left.clear();
    st.right.clear();
    let (header, words) = pack_frames(key.program(), &[vec![vec![17, 17]]]).unwrap();
    let proof = key.prove(&st, &header, &words).unwrap();
    key.verify(&st, &header, &proof).unwrap();
}

#[test]
fn public_tuples_use_the_same_zero_extension_as_component_slots() {
    let (key, mut st, header, words) = two_component();
    st.left.push(vec![42]);
    st.right.push(vec![42, 0, 0]);
    let proof = key.prove(&st, &header, &words).unwrap();
    key.verify(&st, &header, &proof).unwrap();

    // Removing explicit zeros preserves the permutation but changes the transcript.
    st.right[0].truncate(1);
    assert!(key.verify(&st, &header, &proof).is_err());
    let shorter = key.prove(&st, &header, &words).unwrap();
    key.verify(&st, &header, &shorter).unwrap();

    st.right[0].push(1);
    let wrong = key.prove(&st, &header, &words).unwrap();
    assert!(key.verify(&st, &header, &wrong).is_err());
}

fn permutation(damaged: bool) {
    let k = rcs::programs::keccak::callable_permutation(0);
    let program = rcs::Program {
        version: rcs::PROTOCOL_VERSION,
        entry: 0,
        components: vec![k],
    };
    let p = verifier::Program::from_rcs(&program, Profile::default()).unwrap();
    let input = std::array::from_fn::<_, 25, _>(|j| ((j + 13) * 87997) as u64);
    let mut output = input;
    keccak256::keccak_f(&mut output);
    if damaged {
        output[24] ^= 1 << 63;
    }
    let statement = entry_statement(vec![1], [input, output].concat());
    let (header, words) = pack_frames(&p, &[vec![[output, input].concat()]]).unwrap();
    assert_eq!(words.len(), 75);
    let verifier = verifier::Verifier::naive(p).unwrap();
    let proof = verifier.prove(&statement, &header, &words).unwrap();
    let decision = verifier.verify(&statement, &header, &proof);
    if damaged {
        assert!(decision.is_err());
    } else {
        decision.unwrap();
    }
}
#[test]
fn checkpointed_keccak_with_rs64_r1cs() {
    permutation(false);
    permutation(true);
}

#[test]
fn all_children_and_rounds_share_one_matrix_sumcheck() {
    use rcs::verifier::FoldChild;
    let perm = rcs::programs::keccak::callable_permutation(0);
    let source = rcs::Program {
        version: rcs::PROTOCOL_VERSION,
        entry: 0,
        components: vec![perm],
    };
    let key =
        rcs::Verifier::naive(verifier::Program::from_rcs(&source, Profile::default()).unwrap())
            .unwrap();
    let old = key.empty_matrix_pair().unwrap();
    key.decide_pair(&old).unwrap();
    let mut children = Vec::new();
    for salt in [7, 19] {
        let input = std::array::from_fn::<_, 25, _>(|j| (j as u64 + 13) * salt);
        let mut output = input;
        keccak256::keccak_f(&mut output);
        let statement = entry_statement(vec![1], [input, output].concat());
        let (header, words) =
            pack_frames(key.program(), &[vec![[output, input].concat()]]).unwrap();
        let proof = key.prove(&statement, &header, &words).unwrap();
        let eager = key.child_obligations(&statement, &header, &proof).unwrap();
        assert_eq!(eager.keccak.len(), 12);
        let advice = eager.keccak.iter().map(|r| r.value).collect::<Vec<_>>();
        let fresh = key
            .defer_child(&statement, &header, &proof, &advice)
            .unwrap();
        assert_eq!(eager.keccak, fresh.keccak);
        assert!(
            key.defer_child(&statement, &header, &proof, &advice[..11])
                .is_err()
        );
        let mut bad = advice;
        bad[11] += rcs::transcript::ONE;
        assert!(key.defer_child(&statement, &header, &proof, &bad).is_err());
        children.push(FoldChild {
            inherited: old.clone(),
            fresh,
        });
    }
    let proof = key.prove_child_fold(&children).unwrap();
    let pair = key.fold_children(&children, &proof).unwrap();
    key.decide_pair(&pair).unwrap();
    assert_eq!(
        proof.len() / 16,
        2 * key.program().tensor_dimension().max(22) + 2
    );
    assert!(key.fold_children(&children[..1], &proof).is_err());
    children[0].inherited = pair.clone();
    let next = key.prove_child_fold(&children).unwrap();
    key.decide_pair(&key.fold_children(&children, &next).unwrap())
        .unwrap();
    children.swap(0, 1);
    assert!(key.fold_children(&children, &next).is_err());
    let mut bad = pair;
    bad.keccak_value += rcs::transcript::ONE;
    assert!(key.decide_pair(&bad).is_err());
}
/// The second half and the call tuple agree with an alternate permutation.
/// Only the transition from the actual input to the committed midpoint is false.
#[test]
fn midpoint_is_bound_as_the_output_of_the_first_half() {
    let program = rcs::Program {
        version: rcs::PROTOCOL_VERSION,
        entry: 0,
        components: vec![rcs::programs::keccak::callable_permutation(0)],
    };
    let p = verifier::Program::from_rcs(&program, Profile::default()).unwrap();
    let input = [0; 25];
    let mut other = input;
    other[24] = 1 << 63;
    let mut output = other;
    keccak256::keccak_f(&mut output);
    let (h, mut claimed) = pack_frames(&p, &[vec![[output, input].concat()]]).unwrap();
    let (_, alternate) = pack_frames(&p, &[vec![[output, other].concat()]]).unwrap();
    for t in &h.tiles {
        if t.local.offset < 1600 {
            let start = t.source_offset as usize / 64;
            let end = start + (1usize << t.local.free_bits) / 64;
            claimed[start..end].copy_from_slice(&alternate[start..end]);
        }
    }
    let v = verifier::Verifier::naive(p).unwrap();
    let st = entry_statement(vec![1], [input, output].concat());
    let proof = v.prove(&st, &h, &claimed).unwrap();
    assert!(v.verify(&st, &h, &proof).is_err());
}

#[test]
fn checkpoint_in_the_last_partial_packed_block_is_authenticated() {
    use rcs::description::{FieldAffine, Relation, WordSource::Constant};
    const N: usize = 257;
    let input = [1; 25];
    let mut output = input;
    keccak256::keccak_f(&mut output);
    let port = [vec![0, 1], input.to_vec(), output.to_vec()]
        .concat()
        .into_iter()
        .map(Constant)
        .collect::<Vec<_>>();
    let caller = rcs::Component {
        witness_words: 1,
        relation: Relation::FieldR1cs {
            rows: vec![std::array::from_fn(|_| FieldAffine::default())],
        },
        left: vec![port; N],
        right: vec![vec![Constant(0), Constant(0)]],
    };
    let program = rcs::Program {
        version: rcs::PROTOCOL_VERSION,
        entry: 0,
        components: vec![caller, rcs::programs::keccak::callable_permutation(1)],
    };
    let p = verifier::Program::from_rcs(&program, Profile::default()).unwrap();
    let frames = [vec![vec![0]], vec![[output, input].concat(); N]];
    let (h, mut words) = pack_frames(&p, &frames).unwrap();
    assert_eq!(words.len(), 75 * N + 1);
    let v = verifier::Verifier::naive(p).unwrap();
    let st = entry_statement(vec![1, N as u32], vec![]);
    let proof = v.prove(&st, &h, &words).unwrap();
    v.verify(&st, &h, &proof).unwrap();
    let tail = h
        .tiles
        .iter()
        .find(|t| t.component == 1 && t.instance_bits == 0 && t.local.offset == 1536)
        .unwrap();
    words[tail.source_offset as usize / 64] ^= 1 << 63;
    let proof = v.prove(&st, &h, &words).unwrap();
    assert!(v.verify(&st, &h, &proof).is_err());
}

fn two_component() -> (verifier::Verifier, Statement, verifier::Header, Vec<u64>) {
    use rcs::description::{AffineBit, FieldAffine, Layer, Relation, WordSource::*};
    // The all-zero suffix and a word with bit 63 set are both valid.
    // Check (23 + 17u) w (w + value) = 0 against the same bits as the calls.
    let value = (1u64 << 63) | 111;
    let x = FieldAffine {
        constant: [0, 0],
        terms: vec![(0, [23, 17])],
    };
    let y = FieldAffine {
        constant: [value, 0],
        terms: vec![(0, [1, 0])],
    };
    let child = vec![Constant(0), Constant(1), Witness(0)];
    let caller = rcs::Component {
        witness_words: 1,
        relation: Relation::FieldR1cs {
            rows: vec![[x, y, FieldAffine::default()]],
        },
        left: vec![child.clone(); 17],
        right: vec![vec![Constant(0), Constant(0), Witness(0)]],
    };
    let bits = Layer {
        left: vec![AffineBit::wire(1)],
        right: vec![AffineBit::constant(true)],
        add: vec![AffineBit::wire(1)],
    };
    let callee = rcs::Component {
        witness_words: 1,
        relation: Relation::R1cs { constraints: bits },
        left: vec![],
        right: vec![child],
    };
    let program = rcs::Program {
        version: rcs::PROTOCOL_VERSION,
        entry: 0,
        components: vec![caller, callee],
    };
    let p = verifier::Program::from_rcs(&program, Profile::default()).unwrap();
    let st = entry_statement(vec![1, 17], vec![value]);
    let (header, words) = pack_frames(&p, &[vec![vec![value]], vec![vec![value]; 17]]).unwrap();
    (verifier::Verifier::naive(p).unwrap(), st, header, words)
}

#[test]
fn field_and_boolean_gates_share_bit_columns_in_batched_rounds_and_accumulation() {
    let (v, st, h, w) = two_component();
    let p = v.prove(&st, &h, &w).unwrap();
    let q = v.verify_core(&st, &h, &p).unwrap();
    v.decide_fresh(&q).unwrap();
    // This program finishes its tensor coordinates before the carried
    // Keccak matrix. The remaining joint rounds bind its zero-padding.
    assert!(v.program().tensor_dimension() < 22);
    let children = [verifier::FoldChild {
        inherited: v.empty_matrix_pair().unwrap(),
        fresh: verifier::ChildObligations {
            tensor: q,
            keccak: vec![],
        },
    }];
    let joint = v.prove_child_fold(&children).unwrap();
    v.decide_pair(&v.fold_children(&children, &joint).unwrap())
        .unwrap();
    let mut wrong = st.clone();
    wrong.left[0][2] ^= 1;
    let bad = v.prove(&wrong, &h, &w).unwrap();
    assert!(v.verify(&wrong, &h, &bad).is_err());
    // Match every call and public tuple while violating only the field row.
    let mut wrong = st.clone();
    wrong.left[0][2] ^= 1 << 63;
    let x = wrong.left[0][2];
    let (header, words) = pack_frames(v.program(), &[vec![vec![x]], vec![vec![x]; 17]]).unwrap();
    let bad = v.prove(&wrong, &header, &words).unwrap();
    assert!(v.verify(&wrong, &header, &bad).is_err());

    let mut overlap = h.clone();
    overlap.tiles.extend_from_slice(&h.tiles[..1]);
    overlap.tiles.extend_from_slice(&h.tiles[..1]);
    let p = v.prove(&st, &overlap, &w).unwrap();
    v.verify(&st, &overlap, &p).unwrap();
}

#[test]
fn field_and_boolean_components_read_the_unwritten_zero_suffix() {
    let (v, mut st, mut h, words) = two_component();
    // Both components open across absent WHIR lanes with less than one live lane.
    h.word_bits = 16;
    for live in [words.as_slice(), &[]] {
        if live.is_empty() {
            st.left[0].fill(0);
        }
        let implicit = v.prove(&st, &h, live).unwrap();
        v.verify(&st, &h, &implicit).unwrap();
        let mut explicit = live.to_vec();
        explicit.resize(1 << h.word_bits, 0);
        let full = v.prove_owned(&st, &h, explicit).unwrap();
        v.verify(&st, &h, &full).unwrap();
        // Both encodings commit to the same padded table. The shorter opening
        // omits the known zero lanes from each authenticated level-zero row.
        assert_eq!(&implicit[..32], &full[..32]);
        assert_eq!((implicit.last(), full.last()), (Some(&1), Some(&64)));
        assert!(implicit.len() < full.len());
        for lanes in [0, 2, 65] {
            let mut damaged = implicit.clone();
            *damaged.last_mut().unwrap() = lanes;
            assert!(v.verify(&st, &h, &damaged).is_err());
        }
    }
}

#[test]
fn overlapping_tiles_add_in_the_shared_opening() {
    let (key, st, mut header, words) = two_component();
    let repeated = header.tiles.clone();
    header.tiles.extend(repeated.iter().copied());
    let cancelled = key.prove(&st, &header, &words).unwrap();
    assert!(key.verify(&st, &header, &cancelled).is_err());
    header.tiles.extend(repeated);
    let restored = key.prove_owned(&st, &header, words).unwrap();
    key.verify(&st, &header, &restored).unwrap();
}

#[test]
fn initial_support_includes_affine_only_components() {
    use verifier::{Channel, Component, Entry, Program};
    let p = Program {
        profile: Profile::default(),
        input_bits: 0,
        output_bits: 6,
        tuple_words: 2,
        components: vec![Component {
            keccak: false,
            mul256: false,
            slots: [0, 1],
        }],
        tensor: vec![Entry {
            channel: Channel::A,
            row: 0,
            column: None,
            component: 0,
            coefficient: [1, 0],
        }],
    };
    let s = entry_statement(vec![1], vec![]);
    let h = verifier::Header {
        word_bits: 0,
        instance_bits: 0,
        tiles: vec![],
    };
    let v = verifier::Verifier::naive(p).unwrap();
    let proof = v.prove(&s, &h, &[]).unwrap();
    v.verify(&s, &h, &proof).unwrap();
    let mut extra = proof.clone();
    extra.extend([0; 16]);
    assert!(v.verify(&s, &h, &extra).is_err());
}

#[test]
fn valid_permutation_and_balanced_calls_still_check_the_other_boolean_rows() {
    use rcs::description::{AffineBit, Layer, Relation, WordSource};
    let callee = rcs::programs::keccak::callable_permutation(1);
    let caller = rcs::Component {
        witness_words: 51,
        relation: Relation::R1cs {
            constraints: Layer {
                left: vec![AffineBit::default()],
                right: vec![AffineBit::default()],
                add: vec![AffineBit::wire(50 * 64)],
            },
        },
        left: callee.right.clone(),
        right: vec![vec![WordSource::Constant(0), WordSource::Constant(0)]],
    };
    let program = rcs::Program {
        version: rcs::PROTOCOL_VERSION,
        entry: 0,
        components: vec![caller, callee],
    };
    let input = [3u64; 25];
    let mut output = input;
    keccak256::keccak_f(&mut output);
    let frame = [output, input].concat();
    let statement = entry_statement(vec![1, 1], vec![]);
    let verifier = verifier::Verifier::naive(
        verifier::Program::from_rcs(&program, Profile::default()).unwrap(),
    )
    .unwrap();
    for flag in [0, 1] {
        let mut caller = frame.clone();
        caller.push(flag);
        let (h, w) = pack_frames(verifier.program(), &[vec![caller], vec![frame.clone()]]).unwrap();
        let p = verifier.prove(&statement, &h, &w).unwrap();
        let result = verifier.verify(&statement, &h, &p);
        if flag == 0 {
            result.unwrap();
        } else {
            assert!(result.is_err());
        }
    }
}

#[test]
fn subword_tile_binds_a_single_bit_inside_a_committed_word() {
    use verifier::{Channel, Component, Entry, Header, Interval, Program, Tile};
    let p = Program {
        profile: Profile::default(),
        input_bits: 1,
        output_bits: 6,
        tuple_words: 3,
        components: vec![Component {
            keccak: false,
            mul256: false,
            slots: [0, 1],
        }],
        tensor: vec![Entry {
            channel: Channel::Right,
            row: 2,
            column: Some(1),
            component: 0,
            coefficient: [1, 0],
        }],
    };
    let v = verifier::Verifier::naive(p).unwrap();
    let h = Header {
        word_bits: 0,
        instance_bits: 0,
        tiles: vec![Tile {
            component: 0,
            instance_bits: 0,
            local: Interval {
                offset: 1,
                free_bits: 0,
            },
            source_offset: 37,
        }],
    };
    let s = entry_statement(vec![1], vec![1]);
    let proof = v.prove(&s, &h, &[1 << 37]).unwrap();
    v.verify(&s, &h, &proof).unwrap();
    let wrong = v.prove(&s, &h, &[1 << 36]).unwrap();
    assert!(v.verify(&s, &h, &wrong).is_err());
}

#[cfg(feature = "bitz")]
#[test]
fn full_integer_product() {
    let source = rcs::Program {
        version: rcs::PROTOCOL_VERSION,
        entry: 0,
        components: vec![rcs::programs::mul256::callable(0)],
    };
    let p = verifier::Program::from_rcs(&source, Profile::default()).unwrap();
    let key = verifier::Verifier::naive(p.clone()).unwrap();
    // (2^256 - 1)^2 = 2^512 - 2^257 + 1.
    let mut frame = vec![u64::MAX; 16];
    frame[8..12].copy_from_slice(&[1, 0, 0, 0]);
    frame[12] -= 1;
    for damage in [None, Some(8), Some(15)] {
        let mut row = frame.clone();
        if let Some(i) = damage {
            row[i] ^= 1;
        }
        let statement = entry_statement(vec![1], row.clone());
        let (mut header, words) = pack_frames(&p, &[vec![row]]).unwrap();
        assert_eq!(words.len(), 16);
        let proof = key.prove(&statement, &header, &words);
        if damage.is_some() {
            if let Ok(proof) = proof {
                assert!(key.verify(&statement, &header, &proof).is_err());
            }
            continue;
        }
        let mut proof = proof.unwrap();
        key.verify(&statement, &header, &proof).unwrap();
        proof[128] ^= 1;
        assert!(key.verify(&statement, &header, &proof).is_err());
        proof[128] ^= 1;
        header.tiles.clear();
        assert!(key.verify(&statement, &header, &proof).is_err());
    }
}

#[cfg(feature = "bitz")]
#[test]
fn mul256_padded_calls() {
    use rcs::description::{FieldAffine, Relation, WordSource::Constant};
    const N: usize = 67;
    let rows: Vec<_> = (0..N)
        .map(|i| {
            let mut row = vec![0; 16];
            row[0] = i as u64;
            row[7] = u64::MAX;
            let p = u128::from(row[0]) * u128::from(row[7]);
            row[11] = p as u64;
            row[12] = (p >> 64) as u64;
            row
        })
        .collect();
    let caller = rcs::Component {
        witness_words: 1,
        relation: Relation::FieldR1cs {
            rows: vec![std::array::from_fn(|_| FieldAffine::default())],
        },
        left: rows
            .iter()
            .map(|r| {
                [0, 1]
                    .into_iter()
                    .chain(r.iter().copied())
                    .map(Constant)
                    .collect()
            })
            .collect(),
        right: vec![vec![Constant(0), Constant(0)]],
    };
    let source = rcs::Program {
        version: rcs::PROTOCOL_VERSION,
        entry: 0,
        components: vec![caller, rcs::programs::mul256::callable(1)],
    };
    let p = verifier::Program::from_rcs(&source, Profile::default()).unwrap();
    let (mut h, mut words) = pack_frames(&p, &[vec![vec![0]], rows]).unwrap();
    assert_eq!(words.len(), 16 * N + 1);
    let key = verifier::Verifier::naive(p).unwrap();
    let statement = entry_statement(vec![1, N as u32], vec![]);
    // The logical instance order must follow the offsets, even when
    // the physical tile descriptors arrive in reverse order.
    h.tiles.reverse();
    let proof = key.prove(&statement, &h, &words).unwrap();
    key.verify(&statement, &h, &proof).unwrap();
    let mut workspace = rcs::ProverWorkspace::default();
    assert_eq!(workspace.scratch_bytes(), 0);
    let reused = workspace
        .prove_owned(&key, &statement, &h, words.clone())
        .unwrap();
    assert!(proof == reused);
    let bytes = workspace.scratch_bytes();
    assert!(bytes > 0);
    let tile = h
        .tiles
        .iter()
        .find(|t| t.component == 1 && t.instance_bits == 0)
        .unwrap()
        .clone();
    let high = tile.source_offset as usize / 64 + 15;
    words[high] ^= 1;
    assert!(key.prove(&statement, &h, &words).is_err());
    assert!(
        workspace
            .prove_owned(&key, &statement, &h, words.clone())
            .is_err()
    );
    words[high] ^= 1;
    let retry = workspace
        .prove_owned(&key, &statement, &h, words.clone())
        .unwrap();
    assert!(proof == retry);
    assert_eq!(workspace.scratch_bytes(), bytes);
    h.tiles.push(tile);
    assert!(key.prove(&statement, &h, &words).is_err());
}
