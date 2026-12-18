//! Actual access-list structure/count receipts linked into type-2 fee arithmetic.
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
fn case(batch:&mut Batch<'_>,fixture:&Value,positive:bool)->Outcome<()>{
    let raw=decode(fixture["raw"].as_str().unwrap());let mut cells=raw.chunks(32).map(|chunk|(0,word(chunk))).collect::<Vec<_>>();
    let before=batch.admission.len();
    let execution=counted::access::list(batch,fixture,n(fixture,"start"),n(fixture,"end"),n(fixture,"base_clock"),&mut cells)?;
    if positive{assert_eq!(serde_json::to_value(&execution.returns)?,fixture["expected"]);assert!(batch.admission[before..].iter().all(|(_,ok)|*ok));}
    else{assert!(batch.admission[before..].iter().any(|(_,ok)|!*ok),"no failing relation for {}",fixture["label"]);}
    batch.boundary.calls.push(PublicCall{callee:"type2_access_list".into(),arguments:vec![n(fixture,"owner"),raw.len()as u64,
        n(fixture,"start"),n(fixture,"end"),n(fixture,"base_clock")],results:execution.returns});
    batch.declare_input(fixture,&cells)?;Ok(())
}
fn rejected(label:&str,all:&[Compiled],frames:&Frames,boundary:&Boundary)->Outcome<Value>{
    let key=link::program(all,&counts(frames),boundary)?.with_staged_native_bypass();let proof=key.prove(frames)?;
    assert!(!key.verify(&proof),"accepted false access-list statement: {label}");
    Ok(json!({"label":label,"generated_false_proof":true,"rejected":true,"proof_bytes":proof.len()}))
}
fn main()->Outcome<()>{
    parallel::set_num_threads(4);parallel::init();let args=std::env::args().collect::<Vec<_>>();
    if args.len()!=7{return Err("usage: access-replay SOURCES RLP_FIXTURES ACCESS_FIXTURES FEE_FIXTURE OUTPUT smoke|proof".into());}
    let all=word::compile_library(&std::fs::read_to_string(&args[1])?,&BTreeMap::new())?;
    let rlp:Value=serde_json::from_str(&std::fs::read_to_string(&args[2])?)?;
    let fixtures:Value=serde_json::from_str(&std::fs::read_to_string(&args[3])?)?;
    let fees:Value=serde_json::from_str(&std::fs::read_to_string(&args[4])?)?;
    let output=Path::new(&args[5]);std::fs::create_dir_all(output)?;let real=&rlp["positives"][0];
    let settings=FullFields{parse_access:true,..Default::default()};
    let(mut batch,summary)=counted::build_fee_value(&all,real,&fees[0],&settings)?;
    assert_eq!(summary["actual_access_addresses"],json!(5));assert_eq!(summary["actual_access_storage_keys"],json!(20));
    assert_eq!(summary["request_clock"],json!(161));assert_eq!(summary["completion_clock"],json!(165));
    assert_eq!(summary["fee_gas_results"][2],json!(71920));
    let coordinator=find(&all,"helper_type2_access_counted_data");
    assert_eq!(all[coordinator].source().callable.as_ref().unwrap().arguments.len(),14);
    for argument in &all[coordinator].source().callable.as_ref().unwrap().arguments{
        assert!(argument.terms.iter().all(|term|term.register!="access_addresses"&&term.register!="access_storage_keys"));
    }
    let real_header_reads=batch.rows.iter().filter(|row|row["source"].as_str().unwrap().starts_with("rlp_item_header_")).count();
    assert_eq!(real_header_reads,48); // 13 original headers plus 35 actual access headers.
    for fixture in fixtures["positives"].as_array().unwrap(){case(&mut batch,fixture,true)?;}
    batch.balanced();assert!(batch.admission.iter().all(|(_,ok)|*ok));
    let mut report=json!({"scope":"Actual type2 access-list structure and occurrence counts bind fee arithmetic. Addresses are 20-byte strings and keys are 32-byte strings; zeros and duplicates are valid. No warm-set population, signature, state/account, prepayment, settlement or full transaction-validity claim.",
        "summary":summary,"source_bodies":all.len(),"preserved_prior_source_bodies":36,"access_positive_cases":fixtures["positives"].as_array().unwrap().len(),
        "access_negative_cases":fixtures["negatives"].as_array().unwrap().len(),"original_raw_sha256":rlp["original_raw_sha256"],
        "real_access_header_reads":35,"real_access_empty_bases":6,"independent_access_count_arguments_removed":true,
        "inventory":all.iter().zip(&batch.frames).map(|(source,rows)|json!({"name":source.source().name,"visits":rows.len(),"primary_words_per_visit":source.witness_words()})).collect::<Vec<_>>()});
    std::fs::write(output.join("rows.json"),serde_json::to_vec_pretty(&batch.rows)?)?;
    std::fs::write(output.join("boundary.json"),serde_json::to_vec_pretty(&batch.boundary)?)?;
    if args[6]=="proof"{
        let key=link::program(&all,&counts(&batch.frames),&batch.boundary)?.with_staged_native_bypass();let proof=key.prove(&batch.frames)?;
        assert!(key.verify(&proof));std::fs::write(output.join("access-counted.proof"),&proof)?;
        report["positive_proof"]=json!({"accepted":true,"proof_bytes":proof.len()});let mut controls=vec![];
        for(label,counts)in[("forged address count with all fee/public outputs recomputed",(6,20)),
            ("forged key count with all fee/public outputs recomputed",(5,21)),("forged duplicate-style discounts with recomputed fees",(4,19))]{
            let(bad,_)=counted::build_fee_value(&all,real,&fees[0],&FullFields{parse_access:true,access_counts:Some(counts),..Default::default()})?;
            let mut control=rejected(label,&all,&bad.frames,&bad.boundary)?;control["all_local_relations_hold"]=json!(true);controls.push(control);
        }
        for fixture in fixtures["negatives"].as_array().unwrap(){
            let mut bad=Batch::new(&all);case(&mut bad,fixture,false)?;bad.balanced();
            controls.push(rejected(fixture["label"].as_str().unwrap(),&all,&bad.frames,&bad.boundary)?);
        }
        for(label,source,field,value)in[
            ("occurrence-count overflow is not a modular sum","type2_access_keys_more","tail_key_count",u64::MAX),
            ("recursive cursor cannot stay at its own start","type2_access_list_more","entry_end",u64::MAX),
            ("recursive clock cannot stay at its caller clock","type2_access_list_more","entry_clock_next",u64::MAX),
        ]{
            let row=batch.rows.iter().find(|row|row["source"]==source).unwrap();
            let mut inputs=row["inputs"].as_object().unwrap().iter().map(|(name,value)|(name.clone(),value.as_u64().unwrap())).collect::<BTreeMap<_,_>>();
            let replacement=if field=="entry_end"{inputs["cursor"]}else if field=="entry_clock_next"{inputs["clock"]}else{value};
            inputs.insert(field.into(),replacement);
            let mut regenerate=Batch::new(&all);let malformed=regenerate.add(source,inputs)?;
            assert!(!malformed.admitted,"freshly generated advancement/overflow witness unexpectedly admitted");
            let mut frames=batch.frames.clone();frames[find(&all,source)][0]=malformed.frame;
            controls.push(rejected(label,&all,&frames,&batch.boundary)?);
        }
        let mut frames=batch.frames.clone();let index=find(&all,"type2_access_entry");frames[index].remove(0);
        controls.push(rejected("missing actual access-entry receipt",&all,&frames,&batch.boundary)?);
        let mut boundary=batch.boundary.clone();boundary.resources.sends.iter_mut().find(|tuple|tuple[0]==101&&tuple[4]==3).unwrap()[5]^=1;
        controls.push(rejected("changed admitted access-list byte image",&all,&batch.frames,&boundary)?);
        report["rejection_controls"]=json!(controls);
    }else if args[6]!="smoke"{return Err("unknown mode".into());}
    std::fs::write(output.join("report.json"),serde_json::to_vec_pretty(&report)?)?;println!("{report}");Ok(())
}
