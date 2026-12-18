//! Full actual nonce/gas byte binding and bounded integer-reader protocol gate.
#[allow(dead_code)]
#[path="counted-replay.rs"]
mod counted;
use counted::rlp::{Batch,Word,Frames,Outcome};
use rcs::dsl::word::{self,Compiled,link::{self,PublicCall,Boundary}};
use serde_json::{Value,json};
use std::{collections::BTreeMap,path::Path};

fn decode(text:&str)->Vec<u8>{(0..text.len()).step_by(2).map(|i|u8::from_str_radix(&text[i..i+2],16).unwrap()).collect()}
fn word(data:&[u8])->Word{let mut out=[0;4];for(i,&value)in data.iter().enumerate(){out[3-i/8]|=u64::from(value)<<(8*(7-i%8));}out}
fn n(case:&Value,name:&str)->u64{case[name].as_u64().unwrap()}
fn find(all:&[Compiled],name:&str)->usize{all.iter().position(|source|source.source().name==name).unwrap()}
fn counts(frames:&Frames)->Vec<u32>{frames.iter().map(|rows|rows.len()as u32).collect()}
fn column(source:&Compiled,name:&str)->usize{source.layout().iter().find(|word|word.name.as_deref()==Some(name)).unwrap().column as usize}
fn case(batch:&mut Batch<'_>,fixture:&Value,positive:bool)->Outcome<()> {
    let raw=decode(fixture["raw"].as_str().unwrap());let mut cells=raw.chunks(32).map(|chunk|(0,word(chunk))).collect::<Vec<_>>();
    let execution=counted::read_uint64(batch,n(fixture,"owner"),raw.len()as u64,n(fixture,"start"),n(fixture,"length"),n(fixture,"base_clock"),&mut cells,true)?;
    if positive{assert_eq!(execution.returns,[n(fixture,"base_clock")+1,n(fixture,"expected_value")]);assert!(execution.admitted);}
    else{assert!(!execution.admitted);}
    batch.boundary.calls.push(PublicCall{callee:"input_uint64_view".into(),arguments:vec![n(fixture,"owner"),raw.len()as u64,
        n(fixture,"start"),n(fixture,"length"),n(fixture,"base_clock")],results:execution.returns});
    batch.declare_input(fixture,&cells)?;Ok(())
}
fn rejected(label:&str,all:&[Compiled],frames:&Frames,boundary:&Boundary)->Outcome<Value>{
    let key=link::program(all,&counts(frames),boundary)?.with_staged_native_bypass();let proof=key.prove(frames)?;
    assert!(!key.verify(&proof),"accepted false uint64/header claim: {label}");
    Ok(json!({"label":label,"generated_false_proof":true,"rejected":true,"proof_bytes":proof.len()}))
}
fn main()->Outcome<()> {
    parallel::set_num_threads(4);parallel::init();let args=std::env::args().collect::<Vec<_>>();
    if args.len()!=7{return Err("usage: u64-replay SOURCES RLP_FIXTURES UINT_FIXTURES FEE_FIXTURE OUTPUT smoke|proof".into());}
    let all=word::compile_library(&std::fs::read_to_string(&args[1])?,&BTreeMap::new())?;
    let rlp:Value=serde_json::from_str(&std::fs::read_to_string(&args[2])?)?;
    let uint:Value=serde_json::from_str(&std::fs::read_to_string(&args[3])?)?;
    let fee:Value=serde_json::from_str(&std::fs::read_to_string(&args[4])?)?;let real=&rlp["positives"][0];
    let output=Path::new(&args[5]);std::fs::create_dir_all(output)?;
    let(mut batch,summary)=counted::build_nonce_gas(&all,real,&fee[0],None,None)?;
    let coordinator=find(&all,"helper_type2_nonce_gas_counted_data");
    for argument in &all[coordinator].source().callable.as_ref().unwrap().arguments{
        assert!(argument.terms.iter().all(|term|term.register!="nonce"&&term.register!="gas_limit"),"independent nonce/gas logical parameter");
    }
    for fixture in uint["positives"].as_array().unwrap(){case(&mut batch,fixture,true)?;}
    batch.balanced();assert!(batch.admission.iter().all(|(_,ok)|*ok));
    let mut report=json!({"scope":"Actual nonce/gas byte views and complete values now bind the counted fee/gas pipeline. Other scalar decoding, access-list traversal/counts, chain/signature/state/prepayment/transaction validity remain separate.",
        "summary":summary,"uint_positive_cases":uint["positives"].as_array().unwrap().len(),"uint_negative_cases":uint["negatives"].as_array().unwrap().len(),
        "original_raw_sha256":rlp["original_raw_sha256"],"nonce_and_gas_absent_from_logical_arguments":true,
        "inventory":all.iter().zip(&batch.frames).map(|(source,rows)|json!({"name":source.source().name,"visits":rows.len(),"primary_words_per_visit":source.witness_words()})).collect::<Vec<_>>()});
    std::fs::write(output.join("rows.json"),serde_json::to_vec_pretty(&batch.rows)?)?;
    std::fs::write(output.join("boundary.json"),serde_json::to_vec_pretty(&batch.boundary)?)?;
    if args[6]=="proof"{
        let key=link::program(&all,&counts(&batch.frames),&batch.boundary)?.with_staged_native_bypass();let proof=key.prove(&batch.frames)?;
        assert!(key.verify(&proof));std::fs::write(output.join("nonce-gas.proof"),&proof)?;
        report["positive_proof"]=json!({"accepted":true,"proof_bytes":proof.len()});let mut controls=vec![];
        for(label,nonce,gas)in[("forged nonce with recomputed valid fee/public equations",Some(20208),None),
            ("forged gas with recomputed valid fee/public equations",None,Some(199000))]{
            let(bad,_)=counted::build_nonce_gas(&all,real,&fee[0],nonce,gas)?;
            let mut control=rejected(label,&all,&bad.frames,&bad.boundary)?;
            control["all_local_relations_hold"]=json!(true);controls.push(control);
        }
        for fixture in uint["negatives"].as_array().unwrap(){
            let mut bad=Batch::new(&all);case(&mut bad,fixture,false)?;bad.balanced();
            controls.push(rejected(fixture["label"].as_str().unwrap(),&all,&bad.frames,&bad.boundary)?);
        }
        let mut frames=batch.frames.clone();let nonce=find(&all,"input_uint64_view_alignment_0");
        frames[nonce][0][column(&all[nonce],"value")]+=1;
        controls.push(rejected("forged loaded nonce result",&all,&frames,&batch.boundary)?);
        let mut frames=batch.frames.clone();frames[nonce][0][column(&all[nonce],"input_owner")]+=1;
        controls.push(rejected("foreign immutable-input owner for nonce read",&all,&frames,&batch.boundary)?);
        let mut frames=batch.frames.clone();let gas=find(&all,"input_uint64_view_alignment_2");frames[gas].remove(0);
        controls.push(rejected("missing actual gas byte-view implementation",&all,&frames,&batch.boundary)?);
        let mut boundary=batch.boundary.clone();
        boundary.resources.sends.iter_mut().find(|tuple|tuple[0]==101&&tuple[2]==n(real,"run")&&tuple[3]==n(real,"owner")&&tuple[4]==0).unwrap()[8]^=1;
        controls.push(rejected("changed authenticated original header word",&all,&batch.frames,&boundary)?);
        report["rejection_controls"]=json!(controls);
    }else if args[6]!="smoke"{return Err("unknown mode".into());}
    std::fs::write(output.join("report.json"),serde_json::to_vec_pretty(&report)?)?;println!("{report}");Ok(())
}
