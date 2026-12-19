//! Attached complete proofs; source generation and oracles are untimed.
#[path = "native_oracle.rs"]
mod native_oracle;
#[path = "synthetic.rs"]
mod synthetic;
#[path = "../common-layer-profile/support/profile.rs"]
mod trace_profile;
use rcs::{
    verifier::{pack_frames, BooleanBackend, Header, Profile},
    Verifier,
};
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use std::{
    io::{self, BufRead, Write},
    path::PathBuf,
    time::Instant,
};
use synthetic::{Fixture, Frames, Outcome};
fn ms(t: Instant) -> f64 {
    t.elapsed().as_secs_f64() * 1000.
}
fn sha(v: &[u8]) -> String {
    format!("{:x}", Sha256::digest(v))
}
fn whash(v: &[u64]) -> String {
    let mut h = Sha256::new();
    h.update((v.len() as u64).to_le_bytes());
    for w in v {
        h.update(w.to_le_bytes());
    }
    format!("{:x}", h.finalize())
}
fn fhash(v: &Frames) -> String {
    let mut h = Sha256::new();
    h.update((v.len() as u64).to_le_bytes());
    for c in v {
        h.update((c.len() as u64).to_le_bytes());
        for r in c {
            h.update((r.len() as u64).to_le_bytes());
            for w in r {
                h.update(w.to_le_bytes());
            }
        }
    }
    format!("{:x}", h.finalize())
}
pub(crate) fn profile(name: &str) -> Outcome<Profile> {
    let boolean = match name {
        "baseline" => BooleanBackend::Rs64,
        "component" => {
            #[cfg(component_packing_api)]
            {
                BooleanBackend::Rs64Component
            }
            #[cfg(not(component_packing_api))]
            {
                return Err("component API unavailable".into());
            }
        }
        "component_words" => {
            #[cfg(native_words_api)]
            {
                BooleanBackend::Rs64ComponentWords
            }
            #[cfg(not(native_words_api))]
            {
                return Err("native word API unavailable".into());
            }
        }
        _ => return Err("unknown profile".into()),
    };
    Ok(Profile {
        boolean,
        ..Default::default()
    })
}
fn emit(v: Value) -> Outcome<()> {
    println!("{v}");
    io::stdout().flush()?;
    Ok(())
}
struct Run {
    header: Header,
    proof: Vec<u8>,
    pack_ms: f64,
    after_ms: f64,
}
struct Case {
    fixture: Fixture,
    key: Verifier,
    native_words: bool,
    prepared: Option<Prepared>,
}
struct Prepared {
    id: String,
    fault: Option<u64>,
    header: Header,
    words: Vec<u64>,
    metadata: Value,
}
impl Case {
    fn prove(&self, frames: &Frames) -> Outcome<Run> {
        let t = Instant::now();
        let (header, words) = tracing::info_span!("Source frame packing")
            .in_scope(|| pack_frames(self.key.program(), frames, vec![]))?;
        let pack_ms = ms(t);
        let t = Instant::now();
        let proof = self
            .key
            .prove_owned(&self.fixture.statement, &header, words)?;
        Ok(Run {
            header,
            proof,
            pack_ms,
            after_ms: ms(t),
        })
    }
    fn accepts(&self, r: &Run) -> bool {
        self.key
            .verify(&self.fixture.statement, &r.header, &r.proof)
    }
}
pub(crate) fn main() -> Outcome<()> {
    let a = std::env::args().skip(1).collect::<Vec<_>>();
    if a == ["--list"] {
        return emit(json!(synthetic::case_specs()
            .into_iter()
            .map(|s| s.name)
            .collect::<Vec<_>>()));
    }
    if a.len() != 4 {
        return Err("FRESH_OUTPUT CASE baseline|component WORKERS".into());
    }
    let out = PathBuf::from(&a[0]);
    std::fs::create_dir(&out)?;
    let n: usize = a[3].parse()?;
    parallel::set_num_threads(n);
    parallel::init();
    assert_eq!(parallel::num_threads(), n);
    assert_eq!(rayon::current_num_threads(), n);
    let f = synthetic::fixture(&a[1])?;
    let mut source = sha(&serde_json::to_vec(&f.source)?);
    let statement = sha(&serde_json::to_vec(&f.statement)?);
    let p = profile(&a[2])?;
    let key = Verifier::from_rcs(&f.source, p)?;
    let mut c = Case {
        fixture: f,
        key,
        native_words: a[2] == "component_words",
        prepared: None,
    };
    emit(
        json!({"event":"ready","source_sha256":source,"statement_sha256":statement,"statement":c.fixture.statement,"metadata":c.fixture.metadata,"profile":p,"program_id":format!("{:?}",c.key.program_id()),"native_workers":n,"rayon_workers":n}),
    )?;
    for line in io::stdin().lock().lines() {
        let q: Value = serde_json::from_str(&line?)?;
        if q["op"] == "exit" {
            emit(json!({"event":"exit"}))?;
            return Ok(());
        }
        if q["op"] == "select" {
            assert!(c.prepared.is_none(), "unconsumed native witness");
            let name = q["case"].as_str().ok_or("case")?;
            let next = synthetic::fixture(name)?;
            let next_hash = sha(&serde_json::to_vec(&next.source)?);
            let reused = next_hash == source;
            if !reused {
                c.key = Verifier::from_rcs(&next.source, p)?;
            }
            c.fixture = next;
            source = next_hash;
            emit(
                json!({"event":"selected","case":name,"key_reused":reused,"source_sha256":source,
                "statement_sha256":sha(&serde_json::to_vec(&c.fixture.statement)?),"statement":c.fixture.statement,
                "metadata":c.fixture.metadata,"profile":p,"program_id":format!("{:?}",c.key.program_id()),
                "native_workers":n,"rayon_workers":n}),
            )?;
            continue;
        }
        if q["op"] == "verify_external" {
            let bytes = std::fs::read(q["proof_file"].as_str().ok_or("proof_file")?)?;
            let header: Header = serde_json::from_value(q["header"].clone())?;
            emit(
                json!({"event":"verify_external","accepted":c.key.verify(&c.fixture.statement,&header,&bytes),"proof_sha256":sha(&bytes)}),
            )?;
            continue;
        }
        if q["op"] == "controls" {
            let bytes = std::fs::read(q["proof_file"].as_str().ok_or("proof_file")?)?;
            let header: Header = serde_json::from_value(q["header"].clone())?;
            assert!(c.key.verify(&c.fixture.statement, &header, &bytes));
            let mut changed = bytes.clone();
            let middle = changed.len() / 2;
            changed[middle] ^= 1;
            let truncated = bytes[..bytes.len() - 1].to_vec();
            let mut hv = serde_json::to_value(&header)?;
            hv["word_bits"] = json!(header.word_bits + 1);
            let changed_header: Header = serde_json::from_value(hv)?;
            let mut statement = c.fixture.statement.clone();
            statement.counts[0] += 1;
            let mut frames = c.fixture.frames(1);
            frames.pop();
            let bad_component_count = pack_frames(c.key.program(), &frames, vec![]).is_err();
            let mut frames = c.fixture.frames(1);
            let id = frames
                .iter()
                .position(|v| !v.is_empty())
                .ok_or("no frames")?;
            let mut short = frames[id][0].clone();
            short.pop();
            frames[id].push(short);
            let bad_frame_width = pack_frames(c.key.program(), &frames, vec![]).is_err();
            let mut bound_statement = c.fixture.statement.clone();
            bound_statement.counts[0] = u32::MAX;
            let result = json!({"event":"controls",
                "tampered_proof_rejected":!c.key.verify(&c.fixture.statement,&header,&changed),
                "truncated_proof_rejected":!c.key.verify(&c.fixture.statement,&header,&truncated),
                "tampered_header_rejected":!c.key.verify(&c.fixture.statement,&changed_header,&bytes),
                "public_counts_rejected":!c.key.verify(&statement,&header,&bytes),
                "frame_component_count_rejected":bad_component_count,
                "frame_width_rejected":bad_frame_width,
                "out_of_bound_counts_rejected":!c.key.verify(&bound_statement,&header,&bytes)});
            assert!(
                result
                    .as_object()
                    .unwrap()
                    .iter()
                    .filter(|(k, _)| k.as_str() != "event")
                    .all(|(_, v)| v == &json!(true)),
                "{result}"
            );
            emit(result)?;
            continue;
        }
        if q["op"] == "prove_prepared" {
            let p = c.prepared.take().ok_or("no prepared native witness")?;
            assert_eq!(q["id"].as_str(), Some(p.id.as_str()));
            let traced = q["trace"].as_bool().unwrap_or(false);
            let trace = trace_profile::Profile::default();
            let t = Instant::now();
            let proof = if traced {
                tracing::subscriber::with_default(trace.clone(), || {
                    c.key.prove_owned(&c.fixture.statement, &p.header, p.words)
                })?
            } else {
                c.key
                    .prove_owned(&c.fixture.statement, &p.header, p.words)?
            };
            let elapsed = ms(t);
            let t = Instant::now();
            let accepted = c.key.verify(&c.fixture.statement, &p.header, &proof);
            let verify_ms = ms(t);
            assert_eq!(accepted, p.fault.is_none());
            let mut trailing = proof.clone();
            trailing.push(0);
            let trailing_rejected = !c.key.verify(&c.fixture.statement, &p.header, &trailing);
            assert!(trailing_rejected);
            let file = out.join(format!("{}.proof", p.id));
            std::fs::write(&file, &proof)?;
            let mut value = p.metadata;
            value["event"] = json!("sample");
            value["trace"] = json!(traced);
            value["prove_from_native_ms"] = json!(elapsed);
            value["prove_ms"] = json!(elapsed);
            value["prove_after_packing_ms"] = json!(elapsed);
            value["packing_ms"] = json!(0.0);
            value["packing_in_primary"] = json!(false);
            value["accepted"] = json!(accepted);
            value["verify_ms"] = json!(verify_ms);
            value["proof_bytes"] = json!(proof.len());
            value["proof_sha256"] = json!(sha(&proof));
            value["proof_file"] = json!(file);
            value["trailing_rejected"] = json!(trailing_rejected);
            value["span_paths"] = json!(traced.then(|| trace.tree_report()));
            value["span_fields"] = json!(traced.then(|| trace.field_report()));
            emit(value)?;
            continue;
        }
        let salt = q["salt"].as_u64().ok_or("salt")? as usize;
        if q["op"] == "prepare_input" {
            assert!(c.prepared.is_none(), "one owned native witness at a time");
            let id = q["id"].as_str().ok_or("id")?.to_string();
            if !id.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-') {
                return Err("id".into());
            }
            let t = Instant::now();
            let mut frames = c.fixture.frames(salt);
            let generation_ms = ms(t);
            c.fixture.validate_frames(&frames)?;
            let fault = q["fault"].as_u64();
            if let Some(i) = fault {
                frames = c
                    .fixture
                    .invalid_frames(&frames, synthetic::faults()[i as usize]);
            }
            let t = Instant::now();
            let (header, words) = pack_frames(c.key.program(), &frames, vec![])?;
            let native_materialization_ms = ms(t);
            let oracle = native_oracle::check(
                c.key.program(),
                &header,
                &words,
                &frames,
                c.native_words,
                salt,
                q["point_oracle"].as_bool().unwrap_or(false),
            )?;
            let metadata = json!({"event":"prepared","id":id,"salt":salt,"fault":fault,"header":header,"native_input":true,
                "frames_sha256":fhash(&frames),"logical_frames_sha256":oracle["logical_frames_sha256"],
                "packed_words_sha256":whash(&words),"packed_word_count":words.len(),"native_layout":if c.native_words{"component_word_columns"}else{"legacy_bit_planes"},
                "native_oracle":oracle,"generation_ms_excluded":generation_ms,"native_materialization_ms_excluded":native_materialization_ms,
                "primary_boundary":"Starts from owned materialized native W; producer, format materialization, validators and hashes excluded; ABC/tables/weights and commitment/proof work remain inside."});
            c.prepared = Some(Prepared {
                id,
                fault,
                header,
                words,
                metadata: metadata.clone(),
            });
            emit(metadata)?;
            continue;
        }
        if q["op"] == "producer" {
            let t = Instant::now();
            let frames = c.fixture.frames(salt);
            let generation_ms = ms(t);
            c.fixture.validate_frames(&frames)?;
            let natural_words: usize = frames.iter().flatten().map(Vec::len).sum();
            let frame_count: usize = frames.iter().map(Vec::len).sum();
            let widths: std::collections::BTreeSet<_> =
                frames.iter().flatten().map(Vec::len).collect();
            let worker_frame_words =
                1 + (if c.fixture.variable { 9 } else { 3 }) * c.fixture.stages;
            let (collector_ms, collector_sha256) = if q["collect_flat"].as_bool().unwrap_or(false) {
                let t = Instant::now();
                let mut flat = Vec::with_capacity(natural_words);
                for row in frames.iter().flatten() {
                    flat.extend_from_slice(row);
                }
                let elapsed = ms(t);
                assert_eq!(flat.len(), natural_words);
                (Some(elapsed), Some(whash(&flat)))
            } else {
                (None, None)
            };
            let t = Instant::now();
            let (header, words) = pack_frames(c.key.program(), &frames, vec![])?;
            let packing_ms = ms(t);
            emit(
                json!({"event":"producer","salt":salt,"generation_ms":generation_ms,
                "packing_ms":packing_ms,"collector_ms":collector_ms,"collector_sha256":collector_sha256,
                "natural_producer_bytes":natural_words * 8,"natural_frame_words":natural_words,
                "natural_frame_count":frame_count,"natural_component_count":frames.len(),"frame_widths_words":widths,
                "worker_frame_words":worker_frame_words,
                "frames_sha256":fhash(&frames),"packed_words_sha256":whash(&words),
                "packed_word_count":words.len(),"packed_primary_bytes":words.len() * 8,"header":header,
                "input_pretransposed":false,"direct_component_row_packed_producer":false,
                "input_shared_by_profiles":true,"logical_frames_shared_by_profiles":true,"native_layout":if c.native_words{"component_word_columns"}else{"legacy_bit_planes"},
                "natural_layout":"component / visit / source-program u64 word; untransposed natural per-invocation frames",
                "collector_layout":"optional flattening in component/visit/word order; allocation diagnostic, not the tiled committed word layout",
                "boundary":"Producer-only diagnostic: source creation, collector, and pack_frames timed separately. Semantic validation and hashes are outside those timers. Logical source frames are shared; materialized native W layouts may differ between profiles. No materialization cost is charged to prove_from_native_ms."}),
            )?;
            continue;
        }
        if q["op"] == "geometry" {
            let frames = c.fixture.frames(salt);
            emit(
                json!({"event":"geometry","salt":salt,"frames_sha256":fhash(&frames),"geometry":geometry(&c.fixture,&frames)}),
            )?;
            continue;
        }

        let mut frames = c.fixture.frames(salt);
        c.fixture.validate_frames(&frames)?;
        let fault = q["fault"].as_u64();
        if let Some(i) = fault {
            frames = c
                .fixture
                .invalid_frames(&frames, synthetic::faults()[i as usize]);
        }
        let id = q["id"].as_str().ok_or("id")?;
        if !id.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-') {
            return Err("id".into());
        }
        let traced = q["trace"].as_bool().unwrap_or(false);
        let trace = trace_profile::Profile::default();
        let t = Instant::now();
        let r = if traced {
            tracing::subscriber::with_default(trace.clone(), || c.prove(&frames))?
        } else {
            c.prove(&frames)?
        };
        let prove_ms = ms(t);
        let t = Instant::now();
        let accepted = c.accepts(&r);
        let verify_ms = ms(t);
        assert_eq!(accepted, fault.is_none());
        let mut bad = r.proof.clone();
        bad.push(0);
        let trailing_rejected = !c.key.verify(&c.fixture.statement, &r.header, &bad);
        assert!(trailing_rejected);
        let (h, w) = pack_frames(c.key.program(), &frames, vec![])?;
        assert_eq!(serde_json::to_value(&h)?, serde_json::to_value(&r.header)?);
        let file = out.join(format!("{id}.proof"));
        std::fs::write(&file, &r.proof)?;
        emit(
            json!({"event":"sample","id":id,"salt":salt,"fault":fault,"trace":traced,"accepted":accepted,"frames_sha256":fhash(&frames),"packed_words_sha256":whash(&w),"packed_word_count":w.len(),"header":r.header,"prove_ms":prove_ms,"packing_ms":r.pack_ms,"prove_after_packing_ms":r.after_ms,"verify_ms":verify_ms,"proof_bytes":r.proof.len(),"proof_sha256":sha(&r.proof),"proof_file":file,"trailing_rejected":trailing_rejected,"span_paths":traced.then(||trace.tree_report()),"span_fields":traced.then(||trace.field_report())}),
        )?;
    }
    Err("controller ended without exit".into())
}
fn affine(f: &rcs::description::AffineBit, w: &[u64]) -> bool {
    f.terms.iter().fold(f.constant, |v, &b| {
        v ^ (w[b as usize / 64] >> (b % 64) & 1 != 0)
    })
}
pub(crate) fn geometry(f: &Fixture, frames: &Frames) -> Value {
    let (mut rows_total, mut cells, mut old_total, mut new_total, mut old_live, mut new_live) =
        (0, 0, 0, 0, 0, 0);
    let mut records = Vec::new();
    let (mut old_runtime_total, mut new_runtime_total) = (0, 0);
    for (id, (s, visits)) in f.source.components.iter().zip(frames).enumerate() {
        let Some(l) = s.local_r1cs() else { continue };
        let r = l.left.len();
        let n = visits.len();
        let p = n.div_ceil(64);
        let q = r.div_ceil(64);
        let mut a = vec![false; r * p];
        let mut b = vec![false; q * n];
        for (i, w) in visits.iter().enumerate() {
            for j in 0..r {
                if affine(&l.left[j], w) || affine(&l.right[j], w) || affine(&l.add[j], w) {
                    a[j * p + i / 64] = true;
                    b[i * q + j / 64] = true;
                }
            }
        }
        let x = a.iter().filter(|&&v| v).count();
        let y = b.iter().filter(|&&v| v).count();
        let old_runtime = (0..r).filter(|&j| (0..p).any(|i| a[j * p + i])).count() * p;
        let new_runtime = (0..q).filter(|&g| (0..n).any(|i| b[i * q + g])).count() * n;
        old_runtime_total += old_runtime;
        new_runtime_total += new_runtime;
        rows_total += r;
        cells += r * n;
        old_total += a.len();
        new_total += b.len();
        old_live += x;
        new_live += y;
        records.push(json!({"component":id,"rows":r,"visits":n,"baseline_nominal_packs":a.len(),"component_nominal_packs":b.len(),"baseline_nonzero_abc_packs":x,"component_nonzero_abc_packs":y,"baseline_runtime_retained_packs":old_runtime,"component_runtime_retained_packs":new_runtime}));
    }
    json!({"declared_boolean_rows":rows_total,"live_boolean_cells":cells,"baseline_nominal_packs":old_total,"component_nominal_packs":new_total,"baseline_nonzero_abc_packs":old_live,"component_nonzero_abc_packs":new_live,"baseline_runtime_retained_packs":old_runtime_total,"component_runtime_retained_packs":new_runtime_total,"baseline_capacity_cells":64*old_total,"component_capacity_cells":64*new_total,"per_component":records,"boundary":"Independent untimed ABC oracle: nonzero packs count individual occupancy; retained packs filter whole instance-packed rows or whole component-packed row groups, matching runtime filtering."})
}
