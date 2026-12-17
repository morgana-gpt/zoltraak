//! Isolated dense/sparse packing comparison for the unchanged standalone XMSS key.
#[path = "support/xmss_fixture.rs"]
mod fixture;
#[allow(dead_code)]
#[path = "xmss/program.rs"]
mod program;

use rcs::verifier::{Header, Interval, Tile, pack_frames, pack_frames_sparse_keccak};
use serde_json::json;
use std::{cmp::Reverse, time::Instant};

#[global_allocator]
static ALLOCATOR: allocator::Jemalloc = allocator::Jemalloc;

const INPUT: u64 = 1 << 11;
const OUTPUT: u64 = 1 << 12;
const MIDDLE: u64 = 0;
const LANES: &[(usize, usize)] = &[(0, 11), (16, 17)];

fn memory() -> serde_json::Value {
    let status = std::fs::read_to_string("/proc/self/status").unwrap_or_default();
    let read = |key: &str| {
        status.lines().find_map(|line| {
            line.strip_prefix(key)?
                .split_whitespace()
                .next()?
                .parse::<u64>()
                .ok()
        })
    };
    json!({"rss_kib": read("VmRSS:"), "peak_rss_kib": read("VmHWM:")})
}
fn milliseconds(start: Instant) -> f64 {
    start.elapsed().as_secs_f64() * 1000.
}
fn selection(population: usize, mut budget: usize) -> usize {
    let mut selected = 0;
    for bits in (0..usize::BITS).rev() {
        let size = 1usize << bits;
        if population & size != 0 && size <= budget {
            selected += size;
            budget -= size;
        }
    }
    selected
}
fn selected_row(population: usize, selected: usize, index: usize) -> bool {
    selected & (1 << (population ^ index).ilog2()) != 0
}
fn input_is_sparse(row: &[u64]) -> bool {
    row.len() == 50
        && (0..25).all(|lane| {
            LANES.iter().any(|&(lo, hi)| lo <= lane && lane < hi) || row[25 + lane] == 0
        })
}
fn state_words(header: &Header, component: usize, start: u64) -> usize {
    header
        .tiles
        .iter()
        .filter(|tile| {
            tile.component as usize == component
                && tile.local.offset >= start
                && tile.local.offset < start + 1600
        })
        .map(|tile| {
            assert!(tile.local.offset + (1 << tile.local.free_bits) <= start + 1600);
            1usize << (tile.local.free_bits + tile.instance_bits - 6)
        })
        .sum()
}

/// Construct an adversarial table through the public header/word interface.
/// Only input columns are removed. All output/midpoint columns and every
/// non-Keccak component (including complete call tuples) remain unchanged.
fn omit_input_columns(
    header: &Header,
    words: &[u64],
    component: usize,
    selected: usize,
) -> (Header, Vec<u64>) {
    let mut chunks = Vec::<(Tile, Vec<u64>)>::new();
    for (position, tile) in header.tiles.iter().enumerate() {
        let begin = (tile.source_offset / 64) as usize;
        let end = header
            .tiles
            .get(position + 1)
            .map_or(words.len(), |next| (next.source_offset / 64) as usize);
        let data = &words[begin..end];
        if tile.component as usize != component
            || tile.local.offset < INPUT
            || tile.local.offset >= INPUT + 1600
            || selected & (1 << tile.instance_bits) == 0
        {
            chunks.push((*tile, data.to_vec()));
            continue;
        }
        let instances = 1usize << tile.instance_bits;
        let first_lane = ((tile.local.offset - INPUT) / 64) as usize;
        let lane_end = first_lane + (1usize << (tile.local.free_bits - 6));
        assert_eq!(data.len(), (lane_end - first_lane) * instances);
        for &(lo, hi) in LANES {
            let mut lane = first_lane.max(lo);
            let limit = lane_end.min(hi);
            while lane < limit {
                let bits = (limit - lane).ilog2().min(lane.trailing_zeros());
                let count = 1usize << bits;
                let slice = (lane - first_lane) * instances;
                chunks.push((
                    Tile {
                        local: Interval {
                            offset: INPUT + 64 * lane as u64,
                            free_bits: bits as u8 + 6,
                        },
                        ..*tile
                    },
                    data[slice..slice + count * instances].to_vec(),
                ));
                lane += count;
            }
        }
    }
    chunks.sort_by_key(|(_, data)| Reverse(data.len()));
    let mut packed = Vec::new();
    let mut tiles = Vec::new();
    for (mut tile, data) in chunks {
        tile.source_offset = packed.len() as u64 * 64;
        packed.extend(data);
        tiles.push(tile);
    }
    let word_bits = (usize::BITS - (packed.len().max(1) - 1).leading_zeros()) as u8;
    (
        Header {
            word_bits,
            tiles,
            ..header.clone()
        },
        packed,
    )
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let (mut count, mut threads, mut offset) = (1usize, 2usize, 0usize);
    let (mut sparse, mut solve_only, mut negative) = (false, false, false);
    let mut args = std::env::args().skip(1);
    while let Some(argument) = args.next() {
        match argument.as_str() {
            "--count" => count = args.next().ok_or("count")?.parse()?,
            "--threads" => threads = args.next().ok_or("threads")?.parse()?,
            "--fixture-offset" => offset = args.next().ok_or("fixture offset")?.parse()?,
            "--layout" => {
                sparse = match args.next().as_deref() {
                    Some("dense") => false,
                    Some("sparse") => true,
                    _ => return Err("layout".into()),
                }
            }
            "--solve-only" => solve_only = true,
            "--negative" => negative = true,
            _ => return Err(format!("unknown option {argument}").into()),
        }
    }
    if count == 0 || threads == 0 || (negative && (count != 1 || !sparse || solve_only)) {
        return Err("positive count/threads; negatives require one proved sparse signature".into());
    }
    parallel::set_num_threads(threads);
    parallel::init();
    let pairs = fixture::batch_from(offset, count);
    let (claims, signatures): (Vec<_>, Vec<_>) = pairs.into_iter().unzip();
    let mut fixture_bytes = Vec::new();
    for (claim, signature) in claims.iter().zip(&signatures) {
        fixture_bytes.extend(claim.public_key);
        fixture_bytes.extend(claim.message);
        fixture_bytes.extend(signature.to_bytes());
    }
    let fixture_hash = keccak256::hash(&fixture_bytes);
    drop(fixture_bytes);
    let start = Instant::now();
    let model = program::program()?;
    let compile_ms = milliseconds(start);
    let start = Instant::now();
    let (statement, mut frames) = model.solve_frames(&claims, &signatures)?;
    let solve_ms = milliseconds(start);
    let solve_memory = memory();
    let names = zoltraak_witness::xmss_batch::COMPONENT_NAMES;
    assert_eq!(names.len(), statement.counts.len());
    let short = names
        .iter()
        .position(|&name| name == "sponge_short")
        .ok_or("short component")?;
    let keccak = names
        .iter()
        .position(|&name| name == "keccak_f")
        .ok_or("Keccak component")?;
    assert!(model.verifier.program().components[keccak].keccak);
    let population = statement.counts[keccak] as usize;
    let budget = statement.counts[short] as usize;
    let selected = selection(population, budget);
    assert_eq!(frames[keccak].len(), population);
    assert_eq!(frames[short].len(), budget);
    let component_frame_words: Vec<_> = frames
        .iter()
        .map(|rows| rows.first().map_or(0, Vec::len))
        .collect();
    let dense_live_words: usize = frames
        .iter()
        .zip(&component_frame_words)
        .map(|(rows, width)| rows.len() * width)
        .sum::<usize>()
        + 25 * population;
    let mut before = frames[keccak].clone();
    before.sort();
    let start = Instant::now();
    let (header, words) = if sparse {
        pack_frames_sparse_keccak(model.verifier.program(), &mut frames, vec![], budget, LANES)?
    } else {
        pack_frames(model.verifier.program(), &frames, vec![])?
    };
    let pack_ms = milliseconds(start);
    let pack_memory = memory();
    let mut after = frames[keccak].clone();
    after.sort();
    assert_eq!(
        before, after,
        "complete input/output frame multiset changed"
    );
    drop((before, after));
    let input_words = state_words(&header, keccak, INPUT);
    assert_eq!(state_words(&header, keccak, OUTPUT), 25 * population);
    assert_eq!(state_words(&header, keccak, MIDDLE), 25 * population);
    assert_eq!(
        input_words,
        25 * population - if sparse { 13 * selected } else { 0 }
    );
    if sparse {
        for index in 0..population {
            if selected_row(population, selected, index) {
                assert!(input_is_sparse(&frames[keccak][index]));
            }
        }
    }
    assert_eq!(
        words.len(),
        dense_live_words - if sparse { 13 * selected } else { 0 }
    );
    let negative_frames = negative.then(|| frames.clone());
    drop(frames);
    let stack_log = usize::from(header.word_bits).max(leanvm_verifier::MIN_STACKED_LOG);
    let lane_words = 1usize << (stack_log - leanvm_verifier::INITIAL_FOLDING_FACTOR);
    let written = words.len().max(1).next_multiple_of(lane_words);
    let mut result = json!({
        "schema":1,"scope":"standalone XMSS; not an EVM performance result",
        "layout":if sparse {"sparse12"} else {"dense"},"tile_price":0,
        "count":count,"fixture_offset":offset,"fixture_hash":fixture_hash,
        "program_id":model.verifier.program_id().0,
        "statement_hash":keccak256::hash(&serde_json::to_vec(&statement)?),
        "protocol_version":rcs::PROTOCOL_VERSION,"security_bits":leanvm_verifier::SECURITY_BITS,
        "log_inv_rate":statement.log_inv_rate,"threads":threads,
        "profile":model.verifier.program().profile,"component_counts":statement.counts,
        "component_frame_words":component_frame_words,"dense_live_words":dense_live_words,
        "keccak_instances":population,"public_sparse_budget":budget,
        "selected_sparse_instances":if sparse {selected} else {0},
        "input_words":input_words,"output_words":25*population,"midpoint_words":25*population,
        "live_words":words.len(),"written_words":written,"written_whir_lanes":written/lane_words,
        "compact_word_log":header.word_bits,"compact_domain_words":1usize<<header.word_bits,
        "pcs_stack_log":stack_log,"pcs_domain_words":1usize<<stack_log,
        "tiles":header.tiles.len(),"header_json_bytes":serde_json::to_vec(&header)?.len(),
        "compile_ms":compile_ms,"solve_frames_ms":solve_ms,"pack_ms":pack_ms,
        "solve_memory":solve_memory,"pack_memory":pack_memory,"verified":false,
        "allocator":"LeanVM Jemalloc","complete_frame_multiset_preserved":true
    });
    if !solve_only {
        let start = Instant::now();
        let proof = model.verifier.prove_owned(&statement, &header, words)?;
        result["prove_ms"] = json!(milliseconds(start));
        result["prove_memory"] = memory();
        let start = Instant::now();
        let accepted = model.verifier.verify(&statement, &header, &proof);
        result["verify_ms"] = json!(milliseconds(start));
        result["verify_memory"] = memory();
        if !accepted {
            return Err("honest execution proof rejected".into());
        }
        let mut changed = statement.clone();
        changed.read_once[0][0] ^= 1;
        let changed_claim_rejected = !model.verifier.verify(&changed, &header, &proof);
        assert!(changed_claim_rejected);
        result["verified"] = json!(true);
        result["changed_claim_rejected"] = json!(changed_claim_rejected);
        result["proof_bytes"] = json!(proof.len());
        result["proof_hash"] = json!(keccak256::hash(&proof));
    }
    if let Some(mut frames) = negative_frames {
        let mut wrong_policy = frames.clone();
        let host_rejected = pack_frames_sparse_keccak(
            model.verifier.program(),
            &mut wrong_policy,
            vec![],
            population,
            LANES,
        )
        .is_err();
        assert!(host_rejected, "omitting nonzero inputs was not rejected");
        drop(wrong_policy);
        let target = (0..population)
            .find(|&index| selected_row(population, selected, index))
            .ok_or("no sparse block")?;
        let donor = (0..population)
            .find(|&index| {
                !selected_row(population, selected, index)
                    && !input_is_sparse(&frames[keccak][index])
            })
            .ok_or("no dense donor")?;
        frames[keccak].swap(target, donor);
        let nonzero = (0..population)
            .filter(|&index| selected_row(population, selected, index))
            .filter(|&index| !input_is_sparse(&frames[keccak][index]))
            .count();
        assert!(nonzero > 0);
        let (dense_header, dense_words) = pack_frames(model.verifier.program(), &frames, vec![])?;
        let (bad_header, bad_words) =
            omit_input_columns(&dense_header, &dense_words, keccak, selected);
        assert_eq!(state_words(&bad_header, keccak, OUTPUT), 25 * population);
        assert_eq!(state_words(&bad_header, keccak, MIDDLE), 25 * population);
        let start = Instant::now();
        let bad_proof = model
            .verifier
            .prove_owned(&statement, &bad_header, bad_words)?;
        let bad_prove_ms = milliseconds(start);
        let start = Instant::now();
        let verifier_rejected = !model.verifier.verify(&statement, &bad_header, &bad_proof);
        let bad_verify_ms = milliseconds(start);
        assert!(
            verifier_rejected,
            "existing verifier accepted nonzero input omission"
        );
        result["nonzero_omission"] = json!({"host_checked_policy_rejected":host_rejected,
            "nonzero_selected_frames":nonzero,"full_call_frames_preserved":true,
            "all_outputs_and_midpoints_preserved":true,"proof_generated":true,
            "verifier_rejected":verifier_rejected,"prove_ms":bad_prove_ms,"verify_ms":bad_verify_ms,
            "proof_bytes":bad_proof.len(),"memory":memory()});
    }
    println!("{result}");
    Ok(())
}
