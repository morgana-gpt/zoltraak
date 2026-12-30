use rcs::{dsl::{Builder,Program as DslProgram},verifier::{BooleanBackend,Profile,pack_frames},Statement,Verifier};
use serde_json::{Value,json};
use std::{hash::{Hash,Hasher},path::Path,time::Instant};
type Outcome<T> = Result<T,Box<dyn std::error::Error>>;
type Frames = Vec<Vec<Vec<u64>>>;
const NONCE:u64=0xfedcba9876543210;
fn ms(start: Instant) -> f64 {
    start.elapsed().as_secs_f64() * 1000.
}
fn mix(mut n: u64) -> u64 {
    n = (n ^ (n >> 30)).wrapping_mul(0xbf58476d1ce4e5b9);
    n = (n ^ (n >> 27)).wrapping_mul(0x94d049bb133111eb);
    n ^ (n >> 31)
}
fn witness(count: u32, salt: usize) -> (Frames, String, f64) {
    let started = Instant::now();
    let mut hash = std::hash::DefaultHasher::new();
    let rows = (0..count)
        .map(|index| {
            let seed = (u64::from(index) + 1).wrapping_mul(0x9e3779b97f4a7c15)
                ^ (salt as u64).wrapping_mul(0xd1b54a32d192ed03);
            let a = mix(seed);
            let space = u128::from(u64::MAX) - u128::from(a) + 1;
            let b = (u128::from(mix(seed ^ 0xabcdef0123456789)) % space) as u64;
            let sum = a.checked_add(b).unwrap();
            let row = vec![a, b, sum];
            row.hash(&mut hash);
            row
        })
        .collect();
    NONCE.hash(&mut hash);
    let frames = vec![rows, vec![vec![NONCE]]];
    (frames, format!("{:016x}", hash.finish()), ms(started))
}
fn old_key() -> Outcome<(Verifier, Value)> {
    let started = Instant::now();
    let mut worker = Builder::new(3);
    worker.assert_add(worker.input(0), worker.input(1), worker.input(2), 64);
    let entry = Builder::new(1);
    let source = DslProgram::compile(
        1,
        vec![
            worker.finish_permutation(&[]),
            entry.finish(&[]).word_frame(),
        ],
    )?
    .source;
    assert_eq!(source.components[0].witness_words, 3);
    assert_eq!(source.components[1].witness_words, 1);
    let source_ms = ms(started);
    let boolean_rows = source.components[0].local_r1cs().unwrap().left.len();
    assert_eq!(boolean_rows, 65);
    assert!(source.components[0].left.is_empty() && source.components[0].right.is_empty());
    assert!(source.components[1].left.is_empty());
    assert_eq!(source.components[1].right.len(), 1);
    assert_eq!(
        source.components[1].right[0]
            .iter()
            .map(|word| word.evaluate(&[NONCE]))
            .collect::<Vec<_>>(),
        vec![0, 1, NONCE]
    );
    let started = Instant::now();
    let profile = Profile {
        boolean: BooleanBackend::Rs64,
        ..Default::default()
    };
    let key = Verifier::from_rcs(&source, profile)?;
    let prepare_ms = ms(started);
    let metadata = json!({
        "source_build_ms": source_ms,
        "prepare_key_ms": prepare_ms,
        "source_primary_words_per_addition": 3,
        "entry_primary_words": 1,
        "boolean_rows": boolean_rows,
        "padded_boolean_rows": boolean_rows.next_power_of_two(),
        "source": source,
        "profile": profile,
        "program_id": format!("{:?}",key.program_id()),
        "prover_api": "pack_frames then prove_owned; returned packed buffer is transferred without an avoidable clone",
    });
    Ok((key, metadata))
}
fn statement(count: u32) -> Statement {
    Statement {
        counts: vec![count, 1],
        public_input: vec![NONCE],
        initial_ram: vec![],
        final_ram: vec![],
        read_once: vec![],
        log_inv_rate: 1,
    }
}
fn prove_old(
    key: &Verifier,
    count: u32,
    frames: &Frames,
    round: usize,
    checksum: &str,
    generation_ms: f64,
    out: &Path,
) -> Outcome<Value> {
    let public = statement(count);
    let outer = Instant::now();
    let stage = Instant::now();
    let (header, words) = pack_frames(key.program(), frames, vec![])?;
    let pack_ms = ms(stage);
    let packed_words = words.len();
    assert_eq!(packed_words, 3 * count as usize + 1);
    let stage = Instant::now();
    let proof = key.prove_owned(&public, &header, words)?;
    let prove_ms = ms(stage);
    let outer_ms = ms(outer);
    let stage = Instant::now();
    assert!(
        key.verify(&public, &header, &proof),
        "old complete proof rejected"
    );
    let verify_ms = ms(stage);
    if round == 1 {
        std::fs::write(out.join(format!("old_n{count}.proof")), &proof)?;
    }
    Ok(
        json!({"backend":"v14_boolean_rs64","count":count,"round":round,"warmup":round==0,
        "salt":round,"logical_input_checksum_noncryptographic":checksum,"witness_generation_ms":generation_ms,
        "primary_words":packed_words,"outer_prove_ms":outer_ms,"packing_ms":pack_ms,"prove_after_packing_ms":prove_ms,
        "verify_ms":verify_ms,"proof_bytes":proof.len(),"accepted":true,"header":header}),
    )
}
fn main()->Outcome<()> {
 parallel::set_num_threads(4);parallel::init();
 let (key,metadata)=old_key()?;
 let (frames,hash,generation)=witness(64,1);
 let output=std::path::PathBuf::from(std::env::args().nth(1).unwrap());
 let record=prove_old(&key,64,&frames,1,&hash,generation,&output)?;
 for (component,column) in [(0usize,2usize),(1usize,0usize)] {
  let mut wrong=frames.clone();wrong[component][0][column]^=1;
  let (header,words)=pack_frames(key.program(),&wrong,vec![])?;
  let proof=key.prove_owned(&statement(64),&header,words)?;
  assert!(!key.verify(&statement(64),&header,&proof));
 }
 std::fs::write(output.join("preflight.json"),serde_json::to_vec_pretty(&json!({"scope":"old-half correctness smoke only; no comparative timing claim","valid_complete_proof":record,"key":metadata,"wrong_sum_rejected":true,"wrong_nonce_rejected":true}))?)?;
 println!("old complete proof accepted; wrong sum and nonce rejected; frame words=193; Boolean rows=65");Ok(())
}
