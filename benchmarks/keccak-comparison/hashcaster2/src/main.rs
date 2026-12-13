//! Standalone measurement wrapper. All cryptographic protocol entry points come
//! directly from levs57/hashcaster2, including the private functions in its example.
#[path = "../../src/lib.rs"]
mod shared;

#[allow(dead_code)]
mod upstream {
    include!(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../target/hashcaster2/examples/main_protocol.rs"
    ));

    use crate::shared::{digest, states};
    use rayon::prelude::*;
    use serde_json::json;

    const DOMAIN: &[u8] = b"hashcaster2-main";
    const BUCKET_BITS: usize = 6;
    type State = [u64; 25];

    fn ms(d: Duration) -> f64 {
        d.as_secs_f64() * 1e3
    }

    // Input layout conversion only. The actual 24 rounds are upstream's
    // ProtocolState::generate_keccak and the proof is its example's prove_gkr.
    fn pack(input: &[State], dst: &mut [u128]) {
        dst.par_chunks_exact_mut(protocol_state::KECCAK_BITS)
            .zip(input.par_chunks(PACKED_KECCAKS))
            .for_each(|(out, group)| {
                out.fill(0);
                for (i, state) in group.iter().enumerate() {
                    for (lane, &word) in state.iter().enumerate() {
                        for z in 0..64 {
                            let j = protocol_state::state_idx(lane % 5, lane / 5, z);
                            out[j] |= (((word >> z) & 1) as u128) << i;
                        }
                    }
                }
            });
    }

    // Read back every lane of the actual packed input/output, including padding.
    fn unpack(src: &[u128], i: usize) -> State {
        let off = (i / PACKED_KECCAKS) * protocol_state::KECCAK_BITS;
        std::array::from_fn(|lane| {
            let mut word = 0u64;
            for z in 0..64 {
                word |= (((src[off + lane * 64 + z] >> (i % PACKED_KECCAKS)) & 1) as u64) << z;
            }
            word
        })
    }

    pub fn measure() {
        let args: Vec<_> = std::env::args().collect();
        let log_count: usize = args[1].parse().unwrap();
        let workers: usize = args[2].parse().unwrap();
        assert!(matches!(log_count, 12 | 16) && matches!(workers, 1 | 10));
        assert_eq!(rayon::current_num_threads(), workers);
        let count = 1usize << log_count;
        let blocks = count.div_ceil(PACKED_KECCAKS);
        let log_packed_instances = ceil_log2(blocks);
        let mut protocol = ProtocolState::new_blocks(blocks, workers);
        let mut scratch = ChiScratch::new_with_workers_and_bucket_bits(
            log_packed_instances,
            workers,
            BUCKET_BITS,
        );
        assert_eq!(scratch.workers(), workers);
        let capacity = protocol.witness.n_keccaks_capacity();
        let mut runs = Vec::new();
        for run in 0..=7 {
            eprintln!("RUN {run}");
            let input = states(log_count, run);
            let input_hash = digest(&input);
            let start = Instant::now();
            pack(&input, protocol.witness.input_mut());
            let pack_ms = ms(start.elapsed());
            let start = Instant::now();
            protocol.generate_keccak();
            let witness_ms = ms(start.elapsed());
            let start = Instant::now();
            let claim = output_claim(&protocol, log_packed_instances);
            let claim_ms = ms(start.elapsed());

            let mut writer = ProofWriter::new(FsChallenger::new(DOMAIN));
            let mut profile = MainProfile::default();
            let start = Instant::now();
            let out = prove_gkr(
                &mut writer,
                &protocol,
                claim.clone(),
                &mut scratch,
                log_packed_instances,
                (run != 0).then_some(&mut profile),
            );
            let prove_ms = ms(start.elapsed());
            let proof = writer.into_proof();
            let elems = proof.len();
            let transcript_bytes = std::mem::size_of_val(proof.elements());
            assert_eq!(transcript_bytes, elems * 16);
            let mut reader = ProofReader::new(FsChallenger::new(DOMAIN), proof);
            let start = Instant::now();
            let actual = GkrVerifierCfg {
                log_packed_instances,
            }
            .verify(&mut reader, claim.clone())
            .expect("GKR verification");
            reader.finish().expect("complete transcript");
            let verify_ms = ms(start.elapsed());
            assert_eq!(actual.ev, out.ev);
            assert_eq!(actual.t, out.t);
            assert_eq!(actual.r_x, out.r_x);
            assert_eq!(actual.r_y, out.r_y);
            assert_eq!(actual.r_z, out.r_z);
            assert_eq!(actual.r_out, out.r_out);
            let start = Instant::now();
            let input_ev = state_claim_eval(protocol.witness.input(), blocks, false, &actual);
            let input_check_ms = ms(start.elapsed());
            assert_eq!(actual.ev, input_ev);

            // The shared native permutation is used only as an untimed oracle.
            let outputs: Vec<State> = (0..capacity)
                .into_par_iter()
                .map(|i| {
                    let mut expected = input.get(i).copied().unwrap_or([0u64; 25]);
                    assert_eq!(unpack(protocol.witness.input(), i), expected);
                    keccak256::keccak_f(&mut expected);
                    let got = unpack(protocol.witness.output(), i);
                    assert_eq!(got, expected, "output mismatch at row {i} in run {run}");
                    got
                })
                .collect();
            runs.push(json!({
                "run":run, "input_hash":input_hash, "output_hash":digest(&outputs[..count]),
                "verified":true, "input_claim_checked":true, "checked_outputs":count,
                "padding_checked":capacity-count, "pack_ms":pack_ms, "witness_ms":witness_ms,
                "output_claim_ms":claim_ms, "prove_ms":prove_ms, "verify_ms":verify_ms,
                "input_check_ms":input_check_ms, "proof_elements":elems,
                "transcript_bytes":transcript_bytes, "chi_ms":ms(profile.chi),
                "linrounds_ms":ms(profile.linrounds),
                "profiled":run!=0, "input_evaluation":format!("{:032x}",input_ev.raw()),
                "output_evaluation":format!("{:032x}",claim.ev.raw())
            }));
        }
        println!(
            "{}",
            json!({
                "backend":"levs57/hashcaster2", "instances":count, "threads":workers,
                "bucket_bits":BUCKET_BITS, "packed_keccaks":PACKED_KECCAKS,
                "blocks":blocks, "capacity":capacity, "log_packed_instances":log_packed_instances,
                "virtual_blocks":1usize<<log_packed_instances,
                "rounds":protocol_state::KECCAK_ROUNDS, "seed":format!("{:#x}",crate::shared::SEED),
                "commitment":null, "pcs_opening":null, "field":"GF(2^128) POLYVAL",
                "fs":"BLAKE3", "domain":"hashcaster2-main", "runs":runs
            })
        );
    }
}
fn main() {
    upstream::measure()
}
