use flock_core::pcs::ligerito::{LigeritoProfile, LigeritoSecurityConfig};
use leanvm_verifier as whir;

fn main() -> Result<(), String> {
    // Mixer, 19-component XMSS arithmetic, public-table XMSS arithmetic.
    // Each row is (Flock dense dimension, corresponding tiled WHIR stack).
    for (m, stack) in [(24, 18), (28, 22), (25, 18), (29, 22), (26, 18), (30, 22)] {
        let tiled = whir::derive_config(stack, 1).map_err(|e| format!("{e:?}"))?;
        let mut p = LigeritoSecurityConfig::derive_profile_ladder(m, LigeritoProfile::Fast, 4, 3)?;
        if m == 28 {
            assert_eq!(
                p.to_toml_string()?,
                include_str!("../../../common/m28_f4_g3.toml")
            );
        }
        println!(
            "m={} WHIR stack={stack} rates={:?} queries={:?} folds={:?}",
            m, tiled.log_inv_rates, tiled.queries, tiled.folds
        );
        p.levels.truncate(tiled.folds.len());
        assert_eq!(p.levels.len(), tiled.folds.len());
        p.initial_k = tiled.folds[0];
        p.target_security_bits = whir::SECURITY_BITS as usize;
        let mut dim = p.log_n;
        for (i, lv) in p.levels.iter_mut().enumerate() {
            assert_eq!(lv.log_inv_rate, tiled.log_inv_rates[i]);
            // Flock spends one extra coordinate per recursive level.
            lv.k_recursive = tiled.folds[i] + usize::from(i != 0);
            lv.log_num_interleaved = lv.k_recursive;
            dim -= tiled.folds[i];
            lv.log_msg_cols = dim;
            lv.target_security_bits = p.target_security_bits;
            lv.grinding_bits = whir::QUERY_GRINDING_BITS as usize;
            lv.claim_batch_grinding_bits = whir::BATCH_GRINDING_BITS as usize;
            // The F256 prover asserts zero and the verifier rejects any positive fold grind.
            assert_eq!(lv.fold_grinding_bits, 0);
            // Positive Johnson slacks that admit the closest possible integer
            // queries at fixed query grinding, without turning off Fast checks.
            let eta: f64 = [0.0111, 0.003, 0.0018, 0.0033][i];
            lv.eta = Some(eta);
            lv.queries = tiled.queries[i];
            let requested_bits = lv.paper_predicted_bits().1 + lv.grinding_bits as f64;
            while lv.paper_predicted_bits().1 + lv.grinding_bits as f64 <= 128.0 {
                lv.queries += 1;
            }
            // Fast transport's fixed six-bit batch grind assumes log2(L0) < 6
            // (flock-core/src/pcs.rs). Preserve that premise, at both sizes.
            let min_eta = if i == 0 { 2f64.powf(0.5 - 7.) } else { 0. };
            assert!(eta > min_eta);
            let max_bits = -(2f64.powf(-(lv.log_inv_rate as f64) / 2.) + min_eta).log2();
            let bound = ((128 - lv.grinding_bits) as f64 / max_bits).floor() as usize + 1;
            assert_eq!(lv.queries, tiled.queries[i].max(bound));
            (lv.expected_eps_pg_bits, lv.expected_eps_query_bits) = lv.paper_predicted_bits();
            lv.expected_eps_ood_bits = lv.paper_predicted_ood_bits(i == 0);
            let x = lv.log_inv_rate as f64 / 2.0 - (2.0 * eta).log2();
            let y = x + (lv.queries.next_power_of_two().ilog2() as f64).log2();
            lv.expected_eps_claim_batch_bits = 128. - x;
            lv.expected_eps_sumcheck_bits = 255. - x;
            lv.expected_eps_consistency_batch_bits = 128. - y;
            lv.consistency_batch_grinding_bits =
                (y.floor() as usize + 1).max(whir::BATCH_GRINDING_BITS as usize);
            println!(
                "L{i} WHIR q={} yields {requested_bits:.4} on Fast (requires >128). Flock q={} yields {:.4}.",
                tiled.queries[i],
                lv.queries,
                lv.expected_eps_query_bits + lv.grinding_bits as f64
            );
        }
        p.final_block.yr_log_n = dim;
        p.validate()?;
        let (pv, vr) = p.to_prover_verifier_configs()?;
        pv.validate_stratified()?;
        vr.validate_stratified()?;
        println!("Flock m={m} {pv:#?}");
        let config = p.to_toml_string()?;
        for dir in [
            "configs",
            "target/upstream/crates/flock-core/configs/ligerito",
        ] {
            std::fs::write(format!("{dir}/m{m}_fast.toml"), &config).map_err(|e| e.to_string())?;
        }
    }
    Ok(())
}
