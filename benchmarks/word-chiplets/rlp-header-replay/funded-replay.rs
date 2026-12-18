//! Actual header bytes -> existing private scalars -> full funding receipt.
#[allow(dead_code)]
#[path="counted-replay.rs"]
mod counted;
use counted::{FullFields,Funding};
use counted::rlp::{Batch,Frames,Outcome,Word};
use rcs::dsl::word::{self,Compiled,link::{self,Boundary}};
use serde_json::{Value,json};
use std::{collections::BTreeMap,path::Path};
fn array(value:&Value)->Word{value.as_array().unwrap().iter().map(|value|value.as_u64().unwrap()).collect::<Vec<_>>().try_into().unwrap()}
fn find(all:&[Compiled],name:&str)->usize{all.iter().position(|source|source.source().name==name).unwrap()}
fn counts(frames:&Frames)->Vec<u32>{frames.iter().map(|rows|rows.len()as u32).collect()}
fn settings(fixture:&Value,valid:bool)->FullFields{FullFields{parse_access:true,funding:Some(Funding::balance(array(&fixture["balance"]))),expect_all_local:valid,..Default::default()}}
fn rejected(label:&str,all:&[Compiled],batch:&Batch<'_>)->Outcome<Value>{
    let key=link::program(all,&counts(&batch.frames),&batch.boundary)?.with_staged_native_bypass();let proof=key.prove(&batch.frames)?;
    assert!(!key.verify(&proof),"accepted false actual-byte funding statement: {label}");
    Ok(json!({"label":label,"generated_false_proof":true,"rejected":true,"proof_bytes":proof.len()}))
}
fn main()->Outcome<()>{
    parallel::set_num_threads(4);parallel::init();let args=std::env::args().collect::<Vec<_>>();
    if args.len()!=5{return Err("usage: funded-replay SOURCES FIXTURES OUTPUT smoke|proof".into());}
    let all=word::compile_library(&std::fs::read_to_string(&args[1])?,&BTreeMap::new())?;
    let fixtures:Value=serde_json::from_str(&std::fs::read_to_string(&args[2])?)?;let output=Path::new(&args[3]);std::fs::create_dir_all(output)?;
    let index=find(&all,"helper_type2_funded_header");let source=&all[index];assert_eq!(source.witness_words(),90);
    assert!(source.layout().iter().all(|word|word.name.is_some()));
    let callable=source.source().callable.as_ref().unwrap();assert_eq!(callable.arguments.len(),18);assert_eq!(source.source().returns.len(),26);
    for argument in &callable.arguments{assert!(argument.terms.iter().all(|term|term.register!="gas_limit"&&!term.register.starts_with("fee_cap_")
        &&!term.register.starts_with("checked_effective_price_")&&!term.register.starts_with("max_cost_")&&!term.register.starts_with("paid_cost_")));}
    let mut frames=vec![vec![];all.len()];let mut boundary=Boundary::default();let mut rows=vec![];let mut summaries=vec![];
    for fixture in fixtures["positives"].as_array().unwrap(){
        let(batch,summary)=counted::build_fee_value(&all,&fixture["case"],&fixture["fee_fixture"],&settings(fixture,true))?;
        batch.balanced();let public=batch.boundary.calls.last().unwrap();assert_eq!(public.callee,"type2_funded_header");
        assert_eq!(serde_json::to_value(&public.results)?,fixture["expected_results"]);
        assert_eq!(serde_json::to_value(&public.results[..17])?,fixture["expected_header"]);
        let product=find(&all,"helper_gas_u32_price_u256_product");assert_eq!(batch.frames[product].len(),2);
        let header=find(&all,"type2_header_sequence");assert_eq!(batch.frames[header].len(),1);
        summaries.push(json!({"label":fixture["case"]["label"],"original_signed_bytes_unchanged":fixture["original_signed_bytes_unchanged"],
            "synthetic_variant_signature_unchecked":fixture["synthetic_variant_signature_unchecked"],"raw_sha256":fixture["raw_sha256"],"summary":summary}));
        for(target,part)in frames.iter_mut().zip(batch.frames){target.extend(part);}boundary.calls.extend(batch.boundary.calls);
        boundary.resources.sends.extend(batch.boundary.resources.sends);boundary.resources.receives.extend(batch.boundary.resources.receives);rows.extend(batch.rows);
    }
    let original=&summaries[0]["summary"];assert_eq!(original["request_clock"],json!(161));assert_eq!(original["cell_read_clocks"],json!([162,163,164]));assert_eq!(original["completion_clock"],json!(165));
    let mut report=json!({"scope":fixtures["scope"],"source_bodies":all.len(),"preserved_prior_source_bodies":44,"coordinator_primary_words":90,
        "coordinator_logical_arguments":18,"coordinator_returns":26,"positive_cases":summaries.len(),"negative_cases":fixtures["negatives"].as_array().unwrap().len(),
        "original_raw_sha256":fixtures["original_raw_sha256"],"summaries":summaries,"one_actual_header_parse_per_case":true,"two_actual_product_receipts_per_case":true});
    std::fs::write(output.join("frames.json"),serde_json::to_vec_pretty(&frames)?)?;
    std::fs::write(output.join("rows.json"),serde_json::to_vec_pretty(&rows)?)?;
    std::fs::write(output.join("boundary.json"),serde_json::to_vec_pretty(&boundary)?)?;
    if args[4]=="proof"{
        let key=link::program(&all,&counts(&frames),&boundary)?.with_staged_native_bypass();let proof=key.prove(&frames)?;assert!(key.verify(&proof));
        std::fs::write(output.join("funded-header.proof"),&proof)?;report["positive_proof"]=json!({"accepted":true,"proof_bytes":proof.len()});let mut controls=vec![];
        for fixture in fixtures["negatives"].as_array().unwrap(){
            let(batch,_)=counted::build_fee_value(&all,&fixture["case"],&fixture["fee_fixture"],&settings(fixture,false))?;batch.balanced();
            controls.push(rejected(fixture["case"]["label"].as_str().unwrap(),&all,&batch)?);
        }
        let original=&fixtures["positives"][0];let base=settings(original,true);let balance=array(&original["balance"]);
        let mut higher_balance=balance;higher_balance[0]+=1;
        let price=original["fee_fixture"]["inputs"]["fee_cap_0"].as_u64().unwrap();
        for(label,configuration)in[
            ("forged maximum product with recomputed local/public outputs",FullFields{funding:Some(Funding{max_cost:Some([0;5]),..Funding::balance(balance)}),..base.clone()}),
            ("forged paid product with recomputed local/public outputs",FullFields{funding:Some(Funding{paid_cost:Some([0;5]),..Funding::balance(balance)}),..base.clone()}),
            ("forged child effective price with recomputed local/public outputs",FullFields{funding:Some(Funding{child_effective_price:Some([price-1,0,0,0]),..Funding::balance(balance)}),..base.clone()}),
            ("forged child balance while public conditional context stays fixed",FullFields{funding:Some(Funding{child_balance:Some(higher_balance),..Funding::balance(balance)}),..base.clone()}),
            ("forged byte-bound fee cap with recomputed fee and funding outputs",FullFields{fee:Some([price+123,0,0,0]),..base.clone()}),
        ]{
            let(batch,_)=counted::build_fee_value(&all,&original["case"],&original["fee_fixture"],&configuration)?;batch.balanced();
            assert!(batch.admission.iter().all(|(_,ok)|*ok));let mut control=rejected(label,&all,&batch)?;control["all_local_relations_hold"]=json!(true);controls.push(control);
        }
        let high=&fixtures["negatives"][1];let mut configuration=settings(high,true);
        configuration.funding=Some(Funding{max_cost:Some([0;5]),paid_cost:Some([0;5]),..Funding::balance(array(&high["balance"]))});
        let(batch,_)=counted::build_fee_value(&all,&high["case"],&high["fee_fixture"],&configuration)?;batch.balanced();
        let mut control=rejected("forged away complete high products despite actual high-price bytes",&all,&batch)?;control["all_local_relations_hold"]=json!(true);controls.push(control);
        report["rejection_controls"]=json!(controls);
    }else if args[4]!="smoke"{return Err("unknown mode".into());}
    std::fs::write(output.join("report.json"),serde_json::to_vec_pretty(&report)?)?;println!("funded header gate complete");Ok(())
}
