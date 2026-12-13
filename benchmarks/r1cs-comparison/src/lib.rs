use leanvm_verifier as whir;
use serde_json::json;
pub fn digest(words: impl Iterator<Item=u64>) -> String {
    let bytes: Vec<_> = words.flat_map(u64::to_le_bytes).collect();
    keccak256::hash(&bytes).iter().map(|b| format!("{b:02x}")).collect()
}
// Count the encoded opening, including pruned paths, from the actual proof.
// See verifier/src/{wire,ring_switch,whir}.rs in the pinned leanVM checkout.
// Each nonzero grind contributes one 16-byte scalar. The original commitment
// root and the stream length prefix stay in the non-opening part.
pub fn sizes(proof: &rcs::Proof, stack: usize, cfg: &whir::WhirConfig) -> serde_json::Value {
    let total = proof.to_bytes().len();
    let merkle = total - 4 - 16 * proof.stream.len();
    assert_eq!(proof.merkle_openings.len(), cfg.folds.len());
    let nonce = |bits: u32| usize::from(bits != 0);
    let ood = nonce(whir::OOD_GRINDING_BITS) + 1;
    let switch = 64 + nonce(whir::BATCH_GRINDING_BITS);
    let (mut remaining, mut scalars) = (stack, 0usize);
    for (i, &folds) in cfg.folds.iter().enumerate() {
        assert_eq!(proof.merkle_openings[i].len(), cfg.queries[i]);
        remaining -= folds;
        scalars += folds * (4 + nonce(whir::FOLD_GRINDING_BITS));
        scalars += folds + nonce(whir::QUERY_GRINDING_BITS);
        if i + 1 == cfg.folds.len() {
            scalars += (1 << remaining) + 2 * remaining; // residual and tail sumcheck
        } else {
            scalars += 2 + ood; // next root and OOD
        }
    }
    let pcs = merkle + 16 * (scalars + ood + switch);
    json!({
        "proof_bytes": total, "pcs_bytes": pcs, "other_bytes": total - pcs,
        "merkle_bytes": merkle, "whir_stream_bytes": 16 * scalars,
        "initial_ood_bytes": 16 * ood, "ring_switch_bytes": 16 * switch,
        "stream_scalars": proof.stream.len()
    })
}
