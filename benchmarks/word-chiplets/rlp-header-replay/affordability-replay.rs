//! Pure funding/debit composition with two actual full-product receipts.
use rcs::dsl::word::{self,Compiled,link::{self,Boundary,PublicCall}};
use serde_json::{Value,json};
use std::{collections::BTreeMap,path::Path};
type Outcome<T>=Result<T,Box<dyn std::error::Error>>;
type Frames=Vec<Vec<Vec<u64>>>;
type Inputs=BTreeMap<String,u64>;
type Product=[u64;5];
fn counts(frames:&Frames)->Vec<u32>{frames.iter().map(|rows|rows.len()as u32).collect()}
fn find(all:&[Compiled],name:&str)->usize{all.iter().position(|source|source.source().name==name).unwrap()}
fn column(source:&Compiled,name:&str)->usize{source.layout().iter().find(|word|word.name.as_deref()==Some(name)).unwrap().column as usize}
fn array(value:&Value)->Vec<u64>{value.as_array().unwrap().iter().map(|value|value.as_u64().unwrap()).collect()}
fn assign(inputs:&mut Inputs,prefix:&str,values:&[u64]){for(i,value)in values.iter().enumerate(){inputs.insert(format!("{prefix}_{i}"),*value);}}
struct Built {frames:Frames,boundary:Boundary,all_local:bool,results:Vec<u64>}
fn build(all:&[Compiled],case:&Value,max_override:Option<Product>,paid_override:Option<Product>)->Outcome<Built>{
    let product_index=find(all,"helper_gas_u32_price_u256_product");let consumer_index=find(all,"helper_transaction_fee_affordability_debit");
    let mut frames=vec![vec![];all.len()];let gas=case["gas"].as_u64().unwrap();let mut advice=Inputs::from_iter([("gas".into(),gas)]);
    for name in ["max_fee","effective_price","message_value","balance"]{assign(&mut advice,name,&array(&case[name]));}
    let mut all_local=true;
    for(name,prefix,replacement)in[("max_fee","max_cost",max_override),("effective_price","paid_cost",paid_override)]{
        let args=[vec![gas],array(&case[name])].concat();let execution=all[product_index].evaluate(&args)?;
        if max_override.is_none()&&paid_override.is_none(){assert_eq!(serde_json::to_value(&execution.returns)?,case[format!("expected_{prefix}")]);}
        all_local&=execution.admitted;
        let bound=replacement.map(Vec::from).unwrap_or(execution.returns);assign(&mut advice,prefix,&bound);
        frames[product_index].push(execution.frame);
    }
    let source=&all[consumer_index];let physical=source.source().inputs.iter().map(|input|advice[&input.name]).collect::<Vec<_>>();
    let execution=source.evaluate(&physical)?;all_local&=execution.admitted;
    assert!(execution.sends.is_empty()&&execution.receives.is_empty());assert_eq!(execution.calls.len(),2);
    let arguments=[vec![gas],array(&case["max_fee"]),array(&case["effective_price"]),array(&case["message_value"]),array(&case["balance"])].concat();
    let mut boundary=Boundary::default();boundary.calls.push(PublicCall{callee:"transaction_fee_affordability_debit".into(),arguments,results:execution.returns.clone()});
    frames[consumer_index].push(execution.frame);Ok(Built{frames,boundary,all_local,results:execution.returns})
}
fn rejected(label:&str,all:&[Compiled],frames:&Frames,boundary:&Boundary)->Outcome<Value>{
    let key=link::program(all,&counts(frames),boundary)?.with_staged_native_bypass();let proof=key.prove(frames)?;
    assert!(!key.verify(&proof),"accepted false affordability/debit statement: {label}");
    Ok(json!({"label":label,"generated_false_proof":true,"rejected":true,"proof_bytes":proof.len()}))
}
fn main()->Outcome<()>{
    parallel::set_num_threads(4);parallel::init();let args=std::env::args().collect::<Vec<_>>();
    if args.len()!=5{return Err("usage: affordability-replay SOURCES FIXTURES OUTPUT smoke|proof".into());}
    let all=word::compile_library(&std::fs::read_to_string(&args[1])?,&BTreeMap::new())?;
    let fixtures:Value=serde_json::from_str(&std::fs::read_to_string(&args[2])?)?;
    let output=Path::new(&args[3]);std::fs::create_dir_all(output)?;
    let consumer_index=find(&all,"helper_transaction_fee_affordability_debit");let source=&all[consumer_index];
    assert_eq!(source.witness_words(),49);assert_eq!(source.layout().iter().filter(|word|word.name.is_some()).count(),38);
    let mut chiplet_counts=BTreeMap::<String,usize>::new();let mut image_words=0;
    for call in source.chiplets(){*chiplet_counts.entry(format!("{:?}",call.signature)).or_default()+=1;image_words+=call.ports.len();}
    assert_eq!(chiplet_counts,BTreeMap::from([("AddCarry64".into(),18),("FieldMul64".into(),5)]));assert_eq!(image_words,105);
    let mut frames=vec![vec![];all.len()];let mut boundary=Boundary::default();let mut rows=vec![];
    for case in fixtures["positives"].as_array().unwrap(){
        let built=build(&all,case,None,None)?;assert!(built.all_local);assert_eq!(serde_json::to_value(&built.results)?,case["expected_results"]);
        let row=&built.frames[consumer_index][0];
        let required=(0..5).map(|i|row[column(source,&format!("required_cost_{i}"))]).collect::<Vec<_>>();
        assert_eq!(serde_json::to_value(required)?,case["required_cost"]);
        for(target,part)in frames.iter_mut().zip(built.frames){target.extend(part);}boundary.calls.extend(built.boundary.calls);
        rows.push(json!({"label":case["label"],"results":built.results}));
    }
    let mut report=json!({"scope":fixtures["scope"],"source_bodies":all.len(),"preserved_prior_source_bodies":43,
        "positive_cases":rows.len(),"negative_cases":fixtures["negatives"].as_array().unwrap().len(),"consumer_primary_words":49,"consumer_named_words":38,
        "consumer_arithmetic_image_words":image_words,"consumer_chiplet_counts":chiplet_counts,
        "per_invocation_composition_primary_words":265,"per_invocation_composition_image_words":835,
        "composition_cost_excludes_resource_linking_and_declarations":true,"rows":rows});
    std::fs::write(output.join("frames.json"),serde_json::to_vec_pretty(&frames)?)?;
    std::fs::write(output.join("boundary.json"),serde_json::to_vec_pretty(&boundary)?)?;
    if args[4]=="proof"{
        let key=link::program(&all,&counts(&frames),&boundary)?.with_staged_native_bypass();let proof=key.prove(&frames)?;
        assert!(key.verify(&proof));std::fs::write(output.join("affordability.proof"),&proof)?;
        report["positive_proof"]=json!({"accepted":true,"proof_bytes":proof.len()});let mut controls=vec![];
        for case in fixtures["negatives"].as_array().unwrap(){let built=build(&all,case,None,None)?;assert!(!built.all_local);
            controls.push(rejected(case["label"].as_str().unwrap(),&all,&built.frames,&built.boundary)?);}
        let ordinary=fixtures["positives"].as_array().unwrap().iter().find(|case|case["label"]=="gas-charge-does-not-debit-message-value").unwrap();
        for(label,max_cost,paid_cost)in[
            ("forged maximum cost with all local arithmetic and public outputs recomputed",Some([0;5]),None),
            ("forged paid cost with all local arithmetic and public outputs recomputed",None,Some([10,0,0,0,0])),
            ("forged both products with all local arithmetic and public outputs recomputed",Some([0;5]),Some([0;5]))]{
            let built=build(&all,ordinary,max_cost,paid_cost)?;assert!(built.all_local);
            let mut control=rejected(label,&all,&built.frames,&built.boundary)?;control["all_local_relations_hold"]=json!(true);controls.push(control);
        }
        let high=fixtures["negatives"].as_array().unwrap().iter().find(|case|case["label"]=="high-paid-product-is-not-truncated").unwrap();
        let built=build(&all,high,Some([0;5]),Some([0;5]))?;assert!(built.all_local);
        let mut control=rejected("forged away both complete high product limbs with recomputed funded outputs",&all,&built.frames,&built.boundary)?;
        control["all_local_relations_hold"]=json!(true);controls.push(control);
        let mut bad=boundary.clone();let call=bad.calls.iter_mut().find(|call|call.results[0]!=0).unwrap();call.results[5]^=1;
        controls.push(rejected("altered public remaining balance",&all,&frames,&bad)?);
        report["rejection_controls"]=json!(controls);
    }else if args[4]!="smoke"{return Err("unknown mode".into());}
    std::fs::write(output.join("report.json"),serde_json::to_vec_pretty(&report)?)?;println!("affordability: {} positive cases",rows.len());Ok(())
}
