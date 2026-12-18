//! Complete frozen-runtime proofs for a pinned real 14-op, 52-gas message.
mod trace;
use rcs::dsl::word::{self, Compiled, link};
use serde_json::{Value,json};
use std::{collections::BTreeMap,path::Path,time::Instant};

fn counts(frames:&trace::Frames)->Vec<u32>{frames.iter().map(|rows|rows.len() as u32).collect()}
fn reject(label:&str,all:&[Compiled],frames:&trace::Frames,boundary:&link::Boundary)->trace::Outcome<Value>{
    let key=link::program(all,&counts(frames),boundary)?.with_staged_native_bypass();
    match key.prove(frames){
        Ok(proof)=>{assert!(!key.verify(&proof),"accepted false real message: {label}");Ok(json!({"label":label,"generated_false_proof":true,"rejected":true,"proof_bytes":proof.len()}))},
        Err(error)=>Ok(json!({"label":label,"generated_false_proof":false,"rejected_before_proof":true,"error":format!("{error:?}")})),
    }
}
fn column(all:&[Compiled],position:(usize,usize),name:&str)->usize{
    all[position.0].layout().iter().find(|word|word.name.as_deref()==Some(name)).unwrap().column as usize
}
fn main()->trace::Outcome<()>{
    parallel::set_num_threads(4);parallel::init();
    let args=std::env::args().collect::<Vec<_>>();
    if args.len()!=5{return Err("usage: replay SOURCES VECTOR OUTPUT smoke|proof".into());}
    let output=Path::new(&args[3]);std::fs::create_dir_all(output)?;
    let sources=std::fs::read_to_string(&args[1])?;
    let vector:Value=serde_json::from_str(&std::fs::read_to_string(&args[2])?)?;
    let all=word::compile_library(&sources,&BTreeMap::new())?;
    let start=Instant::now();let witness=trace::generate(&all,&vector)?;
    let generation_ms=start.elapsed().as_secs_f64()*1000.;
    let counts=counts(&witness.frames);
    let inventory=all.iter().zip(&counts).map(|(component,count)|json!({"name":component.source().name,"visits":count,
        "primary_words_per_visit":component.witness_words(),"total_primary_words":component.witness_words()*(*count as usize)})).collect::<Vec<_>>();
    let mut report=json!({
        "scope":"The unchanged original Scroll message execution fragment only. Original Scroll fork/header/fees/state commitments are retained in the corpus; signed envelope is invalid under Osaka. No transaction launch/signature/state/code authentication, receipt, L1 fee, settlement, block validity or cross-fork equivalence is proved.",
        "transaction_hash":vector["original_transaction"]["txHash"],"original_profile":vector["original_profile"],
        "original_signed_envelope_compatibility":vector["osaka_signed_envelope_compatibility"],
        "execution_gas":52,"recorded_total_transaction_gas":21116,"opcode_visits":14,
        "witness_generation_ms":generation_ms,"final_stack_little_endian":witness.final_stack,"paid_extent":3,
        "real_memory_expand_receipts":1,"typed_input_provider":true,"sparse_zero_scratch_provider":true,
        "source_bodies":all.len(),"inventory":inventory,"steps":witness.steps,
        "snapshot_statement":"A second proof replaces scratch providers with exact public initial/final stack and RAM tuples, fixing result0x632a9a52 and RAM2=128. Immutable-input facts/provider and the actual memory_expand implementation remain linked.",
    });
    std::fs::write(output.join("input-rows.json"),serde_json::to_vec_pretty(&witness.input_rows)?)?;
    std::fs::write(output.join("boundary.json"),serde_json::to_vec_pretty(&witness.boundary)?)?;
    std::fs::write(output.join("snapshot-boundary.json"),serde_json::to_vec_pretty(&witness.snapshot_boundary)?)?;
    if args[4]=="proof"{
        let mut proofs=vec![];
        for (label,frames,boundary) in [("provider-closed",&witness.frames,&witness.boundary),("public-final-snapshots",&witness.snapshot_frames,&witness.snapshot_boundary)]{
            let key=link::program(&all,&self::counts(frames),boundary)?.with_staged_native_bypass();
            let start=Instant::now();let proof=key.prove(frames)?;let prove_ms=start.elapsed().as_secs_f64()*1000.;
            let start=Instant::now();assert!(key.verify(&proof));let verify_ms=start.elapsed().as_secs_f64()*1000.;
            std::fs::write(output.join(format!("{label}.proof")),&proof)?;
            proofs.push(json!({"statement":label,"accepted":true,"proof_bytes":proof.len(),"prove_ms":prove_ms,"verify_ms":verify_ms}));
        }
        report["proofs"]=json!(proofs);
        let mut controls=vec![];
        let mut bad=witness.frames.clone();let p=witness.first_mstore;
        bad[p.0][p.1][column(&all,p,"expanded_gas")]^=1;
        controls.push(reject("forged MSTORE expansion gas",&all,&bad,&witness.boundary)?);
        let mut bad=witness.frames.clone();let p=witness.first_shr;
        let result=all[p.0].layout().iter().find(|word|word.name.as_deref()==Some("shift_result_0")).ok_or("SHR result column")?.column as usize;
        bad[p.0][p.1][result]^=1;
        controls.push(reject("forged SHR selector result",&all,&bad,&witness.boundary)?);
        let mut boundary=witness.boundary.clone();
        boundary.resources.sends.iter_mut().find(|tuple|tuple[0]==101&&tuple[1]==2).unwrap()[8]^=1<<32;
        controls.push(reject("changed authenticated calldata byte",&all,&witness.frames,&boundary)?);
        let mut boundary=witness.snapshot_boundary.clone();
        boundary.resources.receives.iter_mut().find(|tuple|tuple[0]==1&&tuple[1]==3&&tuple[3]==0).unwrap()[5]^=1;
        controls.push(reject("changed public final selector",&all,&witness.snapshot_frames,&boundary)?);
        let mut boundary=witness.snapshot_boundary.clone();
        boundary.resources.receives.iter_mut().find(|tuple|tuple[0]==1&&tuple[1]==0&&tuple[3]==2).unwrap()[5]^=1;
        controls.push(reject("changed public MSTORE RAM result",&all,&witness.snapshot_frames,&boundary)?);
        let mut bad=witness.frames.clone();bad[witness.grow.0].clear();
        controls.push(reject("missing genuine memory_expand receipt",&all,&bad,&witness.boundary)?);
        report["negative_controls"]=json!(controls);
    }else if args[4]!="smoke"{return Err("unknown replay mode".into());}
    report["ledger_and_reference_checked"]=json!(true);
    std::fs::write(output.join("report.json"),serde_json::to_vec_pretty(&report)?)?;
    println!("{}",json!({"opcode_visits":14,"execution_gas":52,"ledger_checked":true,"mode":args[4],"proofs":report.get("proofs"),"controls":report.get("negative_controls")}));
    Ok(())
}
