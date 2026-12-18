//! Persistent latest-repeated producer for the exact shared 397-covered source slots.
#[path = "covered_once_filtered_profile.rs"]
mod trace_profile;
use rcs::{dsl::word::{self, link::Boundary},word_chiplets::protocol::WordProgram};
use serde_json::{Value,json};
use sha2::{Digest,Sha256};
use std::{collections::BTreeMap,io::{BufRead,Write},path::{Path,PathBuf},time::Instant};
type Outcome<T>=Result<T,Box<dyn std::error::Error>>;
type Frames=Vec<Vec<Vec<u64>>>;
fn ms(start:Instant)->f64{start.elapsed().as_secs_f64()*1000.}
fn sha(raw:&[u8])->String{format!("{:x}",Sha256::digest(raw))}
fn checked(path:&str,expected:&str)->Outcome<Vec<u8>>{let raw=std::fs::read(path)?;assert_eq!(sha(&raw),expected);Ok(raw)}
fn description(sources:&[word::Compiled],counts:&[u32])->Outcome<Value>{
    Ok(json!(sources.iter().enumerate().map(|(id,c)|Ok(json!({"id":id,"name":c.source().name,"count":counts[id],
        "public_description":c.public_description(),"layout":c.layout().iter().map(|w|json!({"column":w.column,"name":w.name,"role":w.role,
            "auxiliary_kind":w.auxiliary_kind.map(|k|format!("{k:?}"))})).collect::<Vec<_>>(),"images":c.images()?})))
        .collect::<Outcome<Vec<_>>>()?))
}
fn save(path:&Path,value:&impl serde::Serialize)->Outcome<()>{std::fs::write(path,serde_json::to_vec_pretty(value)?)?;Ok(())}
fn emit(value:&Value)->Outcome<()>{println!("{value}");std::io::stdout().flush()?;Ok(())}
fn main()->Outcome<()>{
    let args=std::env::args().skip(1).collect::<Vec<_>>();if args.len()!=2{return Err("REQUEST_JSON FRESH_OUTPUT".into());}
    let output=PathBuf::from(&args[1]);if output.exists(){return Err("fresh output required".into());}std::fs::create_dir_all(&output)?;
    parallel::set_num_threads(4);parallel::init();assert_eq!(parallel::num_threads(),4);assert_eq!(rayon::current_num_threads(),4);
    let request_raw=std::fs::read(&args[0])?;let request:Value=serde_json::from_slice(&request_raw)?;
    assert_eq!(request["schemaVersion"],1);assert_eq!(request["empty_boundary"],true);
    let raw=checked(request["prepared_source"]["path"].as_str().unwrap(),request["prepared_source"]["sha256"].as_str().unwrap())?;
    let started=Instant::now();let sources=word::compile_library(std::str::from_utf8(&raw)?,&BTreeMap::new())?;let compile_ms=ms(started);
    let counts=request["counts"].as_array().unwrap().iter().map(|v|u32::try_from(v.as_u64().unwrap()).unwrap()).collect::<Vec<_>>();
    assert_eq!(sources.len(),415);assert_eq!(counts.len(),415);assert_eq!(counts.iter().sum::<u32>(),397);assert_eq!(counts.iter().filter(|&&n|n==0).count(),18);
    let inactive=request["inactive_indices"].as_array().unwrap().iter().map(|v|v.as_u64().unwrap()as usize).collect::<Vec<_>>();
    assert_eq!(inactive,counts.iter().enumerate().filter_map(|(i,&n)|(n==0).then_some(i)).collect::<Vec<_>>());
    for &i in &inactive{let s=sources[i].source();assert!(s.instructions.is_empty()&&s.assertions.is_empty()&&s.sends.is_empty()&&s.receives.is_empty()&&s.calls.is_empty());
        assert!(sources[i].chiplets().is_empty());}
    let desc=description(&sources,&counts)?;save(&output.join("description.json"),&desc)?;
    let context=request["context"]["component"].as_u64().unwrap()as usize;
    let column=request["context"]["column"].as_u64().unwrap()as usize;let base=request["context"]["base"].as_u64().unwrap();
    assert_eq!(context,79);assert_eq!(column,0);assert_eq!(sources[context].source().name,"shared_fault");assert!(sources[context].chiplets().is_empty());
    let mut patterns=BTreeMap::<String,Frames>::new();
    for pattern in request["patterns"].as_array().unwrap(){let raw=checked(pattern["frames_path"].as_str().unwrap(),pattern["sha256"].as_str().unwrap())?;
        let frames:Frames=serde_json::from_slice(&raw)?;assert_eq!(frames.len(),415);
        for(i,frames)in frames.iter().enumerate(){assert_eq!(frames.len(),counts[i]as usize);for frame in frames{assert_eq!(frame.len(),sources[i].witness_words());}}
        patterns.insert(pattern["name"].as_str().unwrap().to_owned(),frames);}
    assert_eq!(patterns.len(),2);
    let started=Instant::now();let key:WordProgram=word::link::program(&sources,&counts,&Boundary::default())?.with_repeated_blocks()?;let key_build_ms=ms(started);
    let source_words:usize=sources.iter().zip(&counts).map(|(s,&n)|s.witness_words()*n as usize).sum();
    let mut family_invocations=BTreeMap::<String,usize>::new();let mut image_words=0;let mut matrix_terms=0;
    for(s,&n)in sources.iter().zip(&counts){for call in s.chiplets(){*family_invocations.entry(format!("{:?}",call.signature)).or_default()+=n as usize;
        image_words+=call.ports.len()*n as usize;matrix_terms+=call.ports.iter().map(|p|p.terms.len()+usize::from(p.constant!=0)).sum::<usize>();}}
    save(&output.join("setup.json"),&json!({"engine":"repeated","runtime_source":"376a3ce902e8df2a223516717d11df25ca85b7fc",
        "request_sha256":sha(&request_raw),"source_sha256":sha(&raw),"source_compile_ms":compile_ms,"key_build_ms":key_build_ms,
        "components":415,"covered":397,"inactive":18,"extra_legacy_entry_words":0,"source_frame_words":source_words,
        "source_frame_bits":64*source_words,"committed_words":key.committed_words(),"family_invocations":family_invocations,
        "arithmetic_live_image_words_excluding_permutation":image_words,"static_matrix_affine_terms_including_inactive_interfaces":matrix_terms,
        "empty_boundary":true,"no_source_semantic_generation_or_admission":true}))?;
    emit(&json!({"event":"ready","engine":"repeated","components":415}))?;
    let mut retained=BTreeMap::<String,Vec<u8>>::new();let mut reports=vec![];
    for line in std::io::stdin().lock().lines(){let command:Value=serde_json::from_str(&line?)?;
        if command["op"]=="exit"{emit(&json!({"event":"exit","engine":"repeated"}))?;return Ok(());}
        assert_eq!(command["op"],"sample");let pattern=command["pattern"].as_str().unwrap();let salt=command["salt"].as_u64().unwrap();
        let trace=command["trace"].as_bool().unwrap();let warmup=command["warmup"].as_bool().unwrap();
        let mut frames=patterns.get(pattern).ok_or("unknown pattern")?.clone();frames[context][0][column]=base^salt;
        let source_frames_sha256=sha(&serde_json::to_vec(&frames)?);
        let started=Instant::now();
        let (proof,profile,trace_data)=if trace{let subscriber=trace_profile::Profile::default();
            let(proof,profile)=tracing::subscriber::with_default(subscriber.clone(),||key.prove_profiled(&frames))?;
            (proof,profile,Some(subscriber))}else{let(proof,profile)=key.prove_profiled(&frames)?;(proof,profile,None)};
        let complete_ms=ms(started);let started=Instant::now();let accepted=key.verify(&proof);let rejection_ms=ms(started);assert!(!accepted);
        let profile=serde_json::to_value(profile)?;
        let geometry=json!({"source_words":source_words,"committed_words":key.committed_words(),"primary_words":profile["primary_words"],
            "live_image_words":profile["live_image_words"],"padded_image_words":profile["padded_image_words"],
            "families":profile["families"].as_array().unwrap().iter().map(|f|json!({"chiplet":f["chiplet"],"live_invocations":f["live_invocations"]})).collect::<Vec<_>>()});
        let result=if let Some(subscriber)=trace_data{assert_eq!(salt,1);assert!(!warmup);assert_eq!(&proof,retained.get(pattern).ok_or("missing retained salt1 proof")?);
            let paths=subscriber.tree_report();let roots=paths.as_array().unwrap().iter().filter(|v|v["path"].as_array().unwrap().len()==1).cloned().collect::<Vec<_>>();
            let root_sum_ms=roots.iter().map(|v|v["inclusive_ms"].as_f64().unwrap()).sum::<f64>();
            json!({"event":"sample","engine":"repeated","pattern":pattern,"salt":salt,"warmup":false,"trace":true,"accepted":false,
                "source_frames_sha256":source_frames_sha256,"proof_bytes":proof.len(),"proof_sha256":sha(&proof),"geometry":geometry,
                "diagnostic":{"proof_ms":complete_ms,"proof_byte_identical":true,"all_roots":roots,"captured_root_sum_ms":root_sum_ms,
                    "uncaptured_work_is_inclusive_iop_not_an_unspanned_residual":true,"profile":profile,"spans":subscriber.report(),"span_paths":paths,"span_fields":subscriber.field_report()}})
        }else{
            if salt==1{std::fs::write(output.join(format!("{pattern}.proof")),&proof)?;save(&output.join(format!("{pattern}.source-frames.json")),&frames)?;retained.insert(pattern.to_owned(),proof.clone());}
            json!({"event":"sample","engine":"repeated","pattern":pattern,"salt":salt,"warmup":warmup,"trace":false,"accepted":false,
                "source_frames_sha256":source_frames_sha256,"proof_sha256":sha(&proof),"complete_from_source_frames_ms":complete_ms,"projection_ms":0.,
                "packing_ms":profile["pack_ms"],"proof_ms":complete_ms,"backend_producer_ms":complete_ms,"rejection_ms":rejection_ms,
                "proof_bytes":proof.len(),"geometry":geometry,"profile":profile})
        };
        reports.push(result.clone());save(&output.join("reports.json"),&reports)?;emit(&result)?;
    }
    Err("controller input ended without exit command".into())
}
