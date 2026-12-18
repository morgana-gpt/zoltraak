//! Complete integer product through the existing fixed chiplet registry.
use rcs::dsl::word::{self,Compiled,link::{self,Boundary,PublicCall}};
use serde_json::{Value,json};
use std::{collections::BTreeMap,path::Path};
type Outcome<T>=Result<T,Box<dyn std::error::Error>>;
type Frames=Vec<Vec<Vec<u64>>>;
fn counts(frames:&Frames)->Vec<u32>{frames.iter().map(|rows|rows.len()as u32).collect()}
fn inputs(case:&Value)->Vec<u64>{
    [vec![case["gas"].as_u64().unwrap()],case["price"].as_array().unwrap().iter().map(|value|value.as_u64().unwrap()).collect()].concat()
}
fn rejected(label:&str,all:&[Compiled],frames:&Frames,boundary:&Boundary)->Outcome<Value>{
    let key=link::program(all,&counts(frames),boundary)?.with_staged_native_bypass();let proof=key.prove(frames)?;
    assert!(!key.verify(&proof),"accepted false complete integer product: {label}");
    Ok(json!({"label":label,"generated_false_proof":true,"rejected":true,"proof_bytes":proof.len()}))
}
fn column(source:&Compiled,name:&str)->usize{source.layout().iter().find(|word|word.name.as_deref()==Some(name)).unwrap().column as usize}
fn main()->Outcome<()>{
    parallel::set_num_threads(4);parallel::init();let args=std::env::args().collect::<Vec<_>>();
    if args.len()!=5{return Err("usage: gas-product-replay SOURCES FIXTURES OUTPUT smoke|proof".into());}
    let all=word::compile_library(&std::fs::read_to_string(&args[1])?,&BTreeMap::new())?;
    let fixtures:Value=serde_json::from_str(&std::fs::read_to_string(&args[2])?)?;
    let output=Path::new(&args[3]);std::fs::create_dir_all(output)?;
    let index=all.iter().position(|source|source.source().name=="helper_gas_u32_price_u256_product").unwrap();let source=&all[index];
    assert_eq!(source.witness_words(),108);assert!(source.layout().iter().all(|word|word.name.is_some()));
    let mut chiplet_counts=BTreeMap::<String,usize>::new();let mut image_words=0;
    for call in source.chiplets(){*chiplet_counts.entry(format!("{:?}",call.signature)).or_default()+=1;image_words+=call.ports.len();}
    assert_eq!(chiplet_counts,BTreeMap::from([("AddCarry64".into(),25),("And64".into(),54),("NarrowMul21".into(),26)]));
    assert_eq!(image_words,365);
    let mut frames=vec![vec![];all.len()];let mut boundary=Boundary::default();let mut rows=vec![];
    for case in fixtures["positives"].as_array().unwrap(){
        let arguments=inputs(case);let execution=source.generate(&arguments)?;
        let expected=case["expected_product"].as_array().unwrap().iter().map(|value|value.as_u64().unwrap()).collect::<Vec<_>>();
        assert_eq!(execution.returns,expected,"independent integer oracle {}",case["label"]);
        assert!(execution.receives.is_empty()&&execution.sends.is_empty()&&execution.calls.is_empty());
        assert_eq!(execution.returns[4]>>32,0);frames[index].push(execution.frame);
        boundary.calls.push(PublicCall{callee:"gas_price_product".into(),arguments,results:execution.returns.clone()});
        rows.push(json!({"label":case["label"],"returns":execution.returns}));
    }
    let mut report=json!({"scope":fixtures["scope"],"source_bodies":all.len(),"preserved_prior_source_bodies":42,
        "positive_cases":rows.len(),"negative_cases":fixtures["negatives"].as_array().unwrap().len(),"primary_words_per_visit":source.witness_words(),
        "named_source_words":source.layout().len(),"arithmetic_image_words":image_words,"chiplet_counts":chiplet_counts,
        "layout":source.layout().iter().map(|word|json!({"name":word.name,"column":word.column,"role":word.role})).collect::<Vec<_>>(),"rows":rows});
    std::fs::write(output.join("boundary.json"),serde_json::to_vec_pretty(&boundary)?)?;
    std::fs::write(output.join("frames.json"),serde_json::to_vec_pretty(&frames)?)?;
    if args[4]=="proof"{
        let key=link::program(&all,&counts(&frames),&boundary)?.with_staged_native_bypass();let proof=key.prove(&frames)?;
        assert!(key.verify(&proof));std::fs::write(output.join("gas-product.proof"),&proof)?;
        report["positive_proof"]=json!({"accepted":true,"proof_bytes":proof.len()});let mut controls=vec![];
        for case in fixtures["negatives"].as_array().unwrap(){
            let arguments=inputs(case);let execution=source.evaluate(&arguments)?;assert!(!execution.admitted);
            let mut bad=vec![vec![];all.len()];bad[index].push(execution.frame);
            let boundary=Boundary{calls:vec![PublicCall{callee:"gas_price_product".into(),arguments,results:execution.returns}],..Default::default()};
            controls.push(rejected(case["label"].as_str().unwrap(),&all,&bad,&boundary)?);
        }
        let high=boundary.calls.iter().position(|call|call.results[4]!=0).unwrap();
        for(label,word)in[("discarding the complete high product limb",4),("altering the top retained 256-bit limb",3),
            ("altering the complete low product limb",0)]{
            let mut bad=boundary.clone();bad.calls[high].results[word]^=if word==4{bad.calls[high].results[word]}else{1};
            let mut control=rejected(label,&all,&frames,&bad)?;control["all_local_relations_hold"]=json!(true);controls.push(control);
        }
        for(label,register)in[("phantom high bits in the final radix column","column_sum_13"),
            ("truncated carry at the 256-bit boundary","column_carry_12"),
            ("incorrect product crossing a physical price limb","product_3_1")]{
            let mut bad=frames.clone();let row=fixtures["positives"].as_array().unwrap().iter().position(|case|case["gas"]==json!(u32::MAX)&&case["price"][3]==json!(u64::MAX)).unwrap();
            bad[index][row][column(source,register)]^=if register=="column_sum_13"{1<<15}else{1};
            controls.push(rejected(label,&all,&bad,&boundary)?);
        }
        report["rejection_controls"]=json!(controls);
    }else if args[4]!="smoke"{return Err("unknown mode".into());}
    std::fs::write(output.join("report.json"),serde_json::to_vec_pretty(&report)?)?;println!("gas product: {} positive cases",rows.len());Ok(())
}
