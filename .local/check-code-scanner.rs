extern crate rcs;
use rcs::{dsl::word, word_chiplets::protocol::WordProgram};
use serde_json::json;

fn code_words(bytes: &[u8; 32]) -> [u64; 4] {
    let mut words = [0; 4];
    for (index, byte) in bytes.iter().enumerate() {
        words[3 - index / 8] |= u64::from(*byte) << (8 * (7 - index % 8));
    }
    words
}
fn reference(bytes: &[u8; 32], initial: u64, count: usize) -> ([u64; 4], u64, u64) {
    let mut advice = [0; 4];
    let mut skip = initial;
    let mut bitmap = 0;
    for (index, byte) in bytes.iter().enumerate() {
        advice[3 - index / 8] |= skip << (8 * (7 - index % 8));
        if index < count {
            if skip != 0 {
                skip -= 1;
            } else {
                if *byte == 0x5b { bitmap |= 1 << index; }
                if (0x60..=0x7f).contains(byte) { skip = u64::from(*byte - 0x5f); }
            }
        }
    }
    (advice, bitmap, skip)
}
fn input(p: &word::Compiled, bytes: &[u8; 32], initial: u64, count: usize) -> Vec<u64> {
    let words = code_words(bytes);
    let (advice, _, _) = reference(bytes, initial, count);
    p.source().inputs.iter().map(|value| {
        if let Some(index) = value.name.strip_prefix("code_word_") {
            words[index.parse::<usize>().unwrap()]
        } else if let Some(index) = value.name.strip_prefix("scan_countdown_") {
            advice[index.parse::<usize>().unwrap()]
        } else {
            match value.name.as_str() {
                "initial_skip" => initial,
                "live_count" => count as u64,
                _ => panic!("unexpected scanner input {}", value.name),
            }
        }
    }).collect()
}
fn checked(p: &word::Compiled, bytes: &[u8; 32], initial: u64, count: usize) -> Vec<u64> {
    let (_, bitmap, next) = reference(bytes, initial, count);
    let e = p.generate(&input(p, bytes, initial, count)).unwrap();
    assert_eq!(e.outputs, vec![bitmap, next]);
    e.frame
}
fn rejected(p: &WordProgram, frames: &[Vec<Vec<u64>>]) -> bool {
    match p.prove(frames) { Ok(proof) => !p.verify(&proof), Err(_) => true }
}
fn main() -> Result<(), Box<dyn std::error::Error>> {
    let all = word::compile_library(&std::fs::read_to_string(".local/word-dsl-v2-code-scanner.json")?, &std::collections::BTreeMap::new())?;
    let full = &all[0]; let partial = &all[1];
    let mut cases = 0;
    for initial in 0..=32 {
        for byte in 0u16..=255 {
            checked(full, &[byte as u8; 32], initial, 32); cases += 1;
        }
    }
    let mut salt = 0xd13a_869c_f21b_7805u64;
    let mut frames = vec![vec![], vec![]];
    for count in 1..32 {
        for initial in 0..=32 {
            let mut bytes = [0; 32];
            for byte in bytes.iter_mut().take(count) {
                salt ^= salt << 13; salt ^= salt >> 7; salt ^= salt << 17;
                *byte = match salt & 3 { 0 => 0x5b, 1 => 0x60 + (salt >> 8) as u8 % 32, _ => salt as u8 };
            }
            checked(partial, &bytes, initial, count); cases += 1;
        }
    }
    for index in 0..32 {
        let mut bytes = [0; 32]; bytes[index] = 0x5b;
        let frame = checked(full, &bytes, 0, 32);
        assert_eq!(full.evaluate(&input(full, &bytes, 0, 32))?.outputs[0], 1 << index);
        if frames[0].len() < 65 { frames[0].push(frame); }
        cases += 1;
    }
    for visit in 0..65 {
        let mut bytes = [0; 32];
        let count = 1 + visit % 31;
        for (index, byte) in bytes.iter_mut().enumerate().take(count) {
            *byte = if index % 4 == 0 { 0x5b } else if index % 4 == 1 { 0x60 + (visit % 32) as u8 } else { 0x00 };
        }
        frames[1].push(checked(partial, &bytes, (visit % 33) as u64, count));
        if frames[0].len() < 65 { frames[0].push(checked(full, &bytes, (visit % 33) as u64, 32)); }
    }
    assert_eq!(frames[0].len(), 65); assert_eq!(frames[1].len(), 65);
    let zero = [0; 32];
    let mut rejected_advice = 0;
    for p in [&full, &partial] {
        let mut values = input(p, &zero, 0, if p.source().inputs.len() == 9 { 32 } else { 15 });
        for limb in 0..4 {
            let column = p.source().inputs.iter().position(|w| w.name == format!("scan_countdown_{limb}")).unwrap();
            for bit in 0..64 {
                values[column] ^= 1 << bit;
                assert!(!p.evaluate(&values)?.admitted);
                values[column] ^= 1 << bit;
                rejected_advice += 1;
            }
        }
    }
    let mut bounds = 0;
    for initial in [33, 63, 64, u64::MAX] {
        assert!(!full.evaluate(&input(full, &zero, initial, 32))?.admitted); bounds += 1;
    }
    let count_column = partial.source().inputs.iter().position(|w| w.name == "live_count").unwrap();
    for count in [0, 32, 33, 63, 64, u64::MAX] {
        let mut values = input(partial, &zero, 0, 1); values[count_column] = count;
        assert!(!partial.evaluate(&values)?.admitted); bounds += 1;
    }
    for count in 1..32 {
        let mut bytes = [0; 32]; bytes[count] = 1;
        assert!(!partial.evaluate(&input(partial, &bytes, 0, count))?.admitted); bounds += 1;
    }
    let program = WordProgram::new(all.iter().map(|p| p.images()).collect::<Result<Vec<_>, _>>()?, vec![65, 65])?;
    let proof = program.prove(&frames)?; assert!(program.verify(&proof));
    for source in 0..2 {
        let column = all[source].layout().iter().position(|w| w.name.as_deref() == Some("scan_limb_0_bitmap")).unwrap();
        let mut wrong = frames.clone(); wrong[source][0][column] ^= 1;
        assert!(!all[source].check_native_relations(&wrong[source][0])?);
        assert!(rejected(&program, &wrong));
    }
    let geometry = all.iter().map(|p| {
        let mut signatures = std::collections::BTreeMap::<String, usize>::new();
        for call in p.chiplets() { *signatures.entry(format!("{:?}", call.signature)).or_default() += 1; }
        json!({"name":p.source().name,"inputs":p.source().inputs.len(),"primary_words":p.witness_words(),"arithmetic_images":p.images().unwrap().matrix.rows.len(),"chiplet_calls":signatures})
    }).collect::<Vec<_>>();
    let report = json!({
        "scope":"Inline scanner fragment only. Both full and canonical-zero-padded partial code words are checked using packed PUSH-countdown advice; no code-owner allocation, ROM/bitmap declaration, cursor linking, expected code hash or Keccak receipt is claimed.",
        "native_semantic_cases":cases,"advice_bit_perturbations_rejected":rejected_advice,"guard_cases_rejected":bounds,
        "full_visits":65,"partial_visits":65,"aggregate_proof_bytes":proof.len(),"altered_bitmap_proofs_rejected":2,
        "bitmap_order":"Bitmap bit i is code byte i, with code bytes in EVM big-endian order.",
        "geometry":geometry
    });
    std::fs::write(".local/code-scanner-proof-report.json", serde_json::to_vec_pretty(&report)?)?;
    println!("{}", report); Ok(())
}
