//! Actual full fee/value/chain byte binding with no extra proof primitive.
#[allow(dead_code)]
#[path="counted-replay.rs"]
mod counted;
use counted::rlp::{Batch,Word,Frames,Outcome};
use counted::FullFields;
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
    let execution=counted::read_uint256(batch,n(fixture,"owner"),raw.len()as u64,n(fixture,"start"),n(fixture,"length"),n(fixture,"base_clock"),&mut cells,true)?;
    if positive{
        let mut expected=vec![n(fixture,"base_clock")+1];
        expected.extend(fixture["expected_limbs"].as_array().unwrap().iter().map(|value|value.as_u64().unwrap()));
        assert_eq!(execution.returns,expected);assert!(execution.admitted);
    }else{assert!(!execution.admitted);}
    batch.boundary.calls.push(PublicCall{callee:"input_uint256_view".into(),arguments:vec![n(fixture,"owner"),raw.len()as u64,
        n(fixture,"start"),n(fixture,"length"),n(fixture,"base_clock")],results:execution.returns});
    batch.declare_input(fixture,&cells)?;Ok(())
}
fn rejected(label:&str,all:&[Compiled],frames:&Frames,boundary:&Boundary)->Outcome<Value>{
    let key=link::program(all,&counts(frames),boundary)?.with_staged_native_bypass();let proof=key.prove(frames)?;
    assert!(!key.verify(&proof),"accepted false full-word claim: {label}");
    Ok(json!({"label":label,"generated_false_proof":true,"rejected":true,"proof_bytes":proof.len()}))
}

fn main()->Outcome<()> {
    parallel::set_num_threads(4);parallel::init();let args=std::env::args().collect::<Vec<_>>();
    if args.len()!=7{return Err("usage: u256-replay SOURCES RLP_FIXTURES WORD_FIXTURES FEE_FIXTURE OUTPUT smoke|proof".into());}
    let all=word::compile_library(&std::fs::read_to_string(&args[1])?,&BTreeMap::new())?;
    let rlp:Value=serde_json::from_str(&std::fs::read_to_string(&args[2])?)?;
    let words:Value=serde_json::from_str(&std::fs::read_to_string(&args[3])?)?;
    let fee:Value=serde_json::from_str(&std::fs::read_to_string(&args[4])?)?;let real=&rlp["positives"][0];
    let output=Path::new(&args[5]);std::fs::create_dir_all(output)?;
    let(mut batch,summary)=counted::build_fee_value(&all,real,&fee[0],&FullFields::default())?;
    let coordinator=find(&all,"helper_type2_fee_value_counted_data");
    for argument in &all[coordinator].source().callable.as_ref().unwrap().arguments{
        assert!(argument.terms.iter().all(|term|term.register!="nonce"&&term.register!="gas_limit"&&term.register!="authorization_count"
            &&!term.register.starts_with("priority_cap_")&&!term.register.starts_with("fee_cap_")),"independent decoded fee/authorization argument");
    }
    assert_eq!(summary["actual_priority_limbs"],json!([54387353197u64,0,0,0]));
    assert_eq!(summary["actual_fee_limbs"],json!([54387353197u64,0,0,0]));
    assert_eq!(summary["actual_value_limbs"],json!([0x5a02e6a2u64,0,0,0]));
    assert_eq!(summary["actual_chain_limbs"],json!([1,0,0,0]));
    for fixture in words["positives"].as_array().unwrap(){case(&mut batch,fixture,true)?;}
    batch.balanced();assert!(batch.admission.iter().all(|(_,ok)|*ok));
    let mut report=json!({"scope":"Actual nonce/gas/priority/fee/value/chain byte views bind counted arithmetic; authorization count is literal zero. Chain equality is against explicit caller context, not authenticated configuration. Access-list children/counts, signatures, state, affordability/prepayment and transaction validity remain separate.",
        "summary":summary,"word_positive_cases":words["positives"].as_array().unwrap().len(),"word_negative_cases":words["negatives"].as_array().unwrap().len(),
        "original_raw_sha256":rlp["original_raw_sha256"],"independent_fee_and_authorization_arguments_removed":true,
        "inventory":all.iter().zip(&batch.frames).map(|source_rows|json!({"name":source_rows.0.source().name,"visits":source_rows.1.len(),"primary_words_per_visit":source_rows.0.witness_words()})).collect::<Vec<_>>()});
    std::fs::write(output.join("rows.json"),serde_json::to_vec_pretty(&batch.rows)?)?;
    std::fs::write(output.join("boundary.json"),serde_json::to_vec_pretty(&batch.boundary)?)?;
    if args[6]=="proof"{
        let key=link::program(&all,&counts(&batch.frames),&batch.boundary)?.with_staged_native_bypass();let proof=key.prove(&batch.frames)?;
        assert!(key.verify(&proof));std::fs::write(output.join("fee-value.proof"),&proof)?;
        report["positive_proof"]=json!({"accepted":true,"proof_bytes":proof.len()});let mut controls=vec![];
        let price=54387353197u64;
        for(label,settings)in[
            ("forged high fee limb with valid recomputed price",FullFields{fee:Some([price,0,0,1]),..Default::default()}),
            ("forged priority and fee receipts with valid recomputed price",FullFields{priority:Some([price+123,0,0,0]),fee:Some([price,0,0,1]),..Default::default()}),
            ("forged high transaction-value limb",FullFields{value:Some([0x5a02e6a2,0,0,1]),..Default::default()}),
            ("forged high decoded chain and matching context",FullFields{chain:Some([1,1,0,0]),expected_chain:[1,1,0,0],..Default::default()}),
            ("phantom type2 authorization count with valid recomputed fees",FullFields{authorization_count:Some(1),..Default::default()}),
        ]{
            let(bad,_)=counted::build_fee_value(&all,real,&fee[0],&settings)?;
            let mut control=rejected(label,&all,&bad.frames,&bad.boundary)?;control["all_local_relations_hold"]=json!(true);controls.push(control);
        }
        for(label,expected)in[("wrong expected chain context",[2,0,0,0]),("nonzero high expected-chain limb",[1,0,1,0])]{
            let(bad,_)=counted::build_fee_value(&all,real,&fee[0],&FullFields{expected_chain:expected,expect_all_local:false,..Default::default()})?;
            controls.push(rejected(label,&all,&bad.frames,&bad.boundary)?);
        }
        for fixture in words["negatives"].as_array().unwrap(){
            let mut bad=Batch::new(&all);case(&mut bad,fixture,false)?;bad.balanced();
            controls.push(rejected(fixture["label"].as_str().unwrap(),&all,&bad.frames,&bad.boundary)?);
        }
        let mut frames=batch.frames.clone();let reader=find(&all,"input_uint256_view_alignment_1");
        frames[reader][0][column(&all[reader],"first_word_3")]^=1;
        controls.push(rejected("altered actual priority input word",&all,&frames,&batch.boundary)?);
        let mut frames=batch.frames.clone();let reader=find(&all,"input_uint256_view_alignment_1");frames[reader].remove(1);
        controls.push(rejected("missing actual maximum-fee reader",&all,&frames,&batch.boundary)?);
        let mut boundary=batch.boundary.clone();
        boundary.calls.iter_mut().find(|call|call.callee=="type2_fee_value_counted_data").unwrap().results[12]^=1;
        controls.push(rejected("changed public high value limb",&all,&batch.frames,&boundary)?);
        report["rejection_controls"]=json!(controls);
    }else if args[6]!="smoke"{return Err("unknown mode".into());}
    std::fs::write(output.join("report.json"),serde_json::to_vec_pretty(&report)?)?;println!("{report}");Ok(())
}
