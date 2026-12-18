//! Actual RLP data span -> readonly byte counts -> fee/gas helper receipts.
#[allow(dead_code)]
#[path="replay.rs"]
pub(crate) mod rlp;
#[path="access-trace.rs"]
pub(crate) mod access;
use rcs::dsl::word::{self,Compiled,Execution,link::{self,Boundary,PublicCall}};
use serde_json::{Value,json};
use std::{collections::BTreeMap,path::Path};
use rlp::{Batch,Inputs,Frames,Word,Outcome};

fn assign(inputs:&mut Inputs,prefix:&str,word:Word){for(i,value)in word.into_iter().enumerate(){inputs.insert(format!("{prefix}_{i}"),value);}}
fn find(all:&[Compiled],name:&str)->usize{all.iter().position(|source|source.source().name==name).unwrap()}
fn counts(frames:&Frames)->Vec<u32>{frames.iter().map(|rows|rows.len()as u32).collect()}
fn bytes(word:Word)->Vec<u8>{word.into_iter().rev().flat_map(u64::to_be_bytes).collect()}
pub(crate) fn logical_arguments(source:&Compiled,inputs:&Inputs)->Vec<u64>{
    // Evaluate the declared logical projection, never all physical inputs.
    source.source().callable.as_ref().unwrap().arguments.iter().map(|expression|{
        let mut result=expression.constant;
        for term in &expression.terms{assert_eq!(term.coefficient,1);result^=inputs[&term.register];}
        result
    }).collect()
}
fn prefix(batch:&mut Batch<'_>,data:Word,length:u64)->Outcome<Execution>{
    let mut inputs=Inputs::from_iter([("prefix_bytes".into(),length)]);assign(&mut inputs,"data",data);
    let execution=batch.add("helper_input_nonzero_prefix",inputs)?;
    let expected=bytes(data)[..length as usize].iter().filter(|&&byte|byte!=0).count()as u64;
    assert_eq!(execution.returns,[expected]);Ok(execution)
}
fn result_name(name:&str)->String{
    match name{"next_clock"=>"clock".into(),"data_start"=>"source_start".into(),"data_length"=>"total_length".into(),_=>format!("read_{name}")}
}

fn build<'a>(all:&'a[Compiled],case:&Value,fee_fixture:&Value,forged_counts:Option<(u64,u64)>,exercise_prefixes:bool)->Outcome<(Batch<'a>,Value)>{
    build_impl(all,case,fee_fixture,forged_counts,exercise_prefixes,false,None,None,None)
}
pub(crate) fn read_uint256(batch:&mut Batch<'_>,owner:u64,envelope_end:u64,start:u64,length:u64,clock:u64,
    cells:&mut[(u64,Word)],inactive_max:bool)->Outcome<Execution>{
    let mut inputs=Inputs::from_iter([("input_owner".into(),owner),("envelope_end".into(),envelope_end),
        ("source_start".into(),start),("byte_length".into(),length),("clock".into(),clock)]);
    let name=if length==0{"input_uint256_view_empty".into()}else{
        let index=(start/32)as usize;let(time,value)=cells[index];
        assign(&mut inputs,"first_word",value);inputs.insert("first_time".into(),time);
        let crossing=start%32+length>32;
        let(time,value)=if !crossing&&inactive_max{(u64::MAX,[u64::MAX;4])}
            else{cells.get(index+1).copied().unwrap_or((0,[0;4]))};
        assign(&mut inputs,"second_word",value);inputs.insert("second_time".into(),time);
        format!("input_uint256_view_alignment_{}",start%32/8)
    };
    let execution=batch.add(&name,inputs)?;batch.apply(&execution,owner,cells);Ok(execution)
}
#[derive(Clone)]
pub(crate) struct FullFields {
    pub(crate) expected_chain:Word,
    pub(crate) priority:Option<Word>,pub(crate) fee:Option<Word>,
    pub(crate) value:Option<Word>,pub(crate) chain:Option<Word>,
    pub(crate) authorization_count:Option<u64>,pub(crate) expect_all_local:bool,
    pub(crate) parse_access:bool,pub(crate) access_counts:Option<(u64,u64)>,
    pub(crate) funding:Option<Funding>,
}
#[derive(Clone)]
pub(crate) struct Funding {
    pub(crate) balance:Word,
    pub(crate) child_balance:Option<Word>,pub(crate) child_effective_price:Option<Word>,
    pub(crate) max_cost:Option<[u64;5]>,pub(crate) paid_cost:Option<[u64;5]>,
}
impl Funding{
    pub(crate) fn balance(balance:Word)->Self{Self{balance,child_balance:None,child_effective_price:None,max_cost:None,paid_cost:None}}
}
impl Default for FullFields{
    fn default()->Self{Self{expected_chain:[1,0,0,0],priority:None,fee:None,value:None,chain:None,
        authorization_count:None,expect_all_local:true,parse_access:false,access_counts:None,funding:None}}
}
pub(crate) fn build_fee_value<'a>(all:&'a[Compiled],case:&Value,fee_fixture:&Value,settings:&FullFields)->Outcome<(Batch<'a>,Value)>{
    build_impl(all,case,fee_fixture,None,false,true,None,None,Some(settings))
}
pub(crate) fn read_uint64(batch:&mut Batch<'_>,owner:u64,envelope_end:u64,start:u64,length:u64,clock:u64,
    cells:&mut[(u64,Word)],inactive_max:bool)->Outcome<Execution>{
    let mut inputs=Inputs::from_iter([("input_owner".into(),owner),("envelope_end".into(),envelope_end),
        ("source_start".into(),start),("byte_length".into(),length),("clock".into(),clock)]);
    let name=if length==0{"input_uint64_view_empty".into()}else{
        let index=(start/32)as usize;let(time,value)=cells[index];
        assign(&mut inputs,"first_word",value);inputs.insert("first_time".into(),time);
        if start%32/8==3{
            let crossing=start%32+length>32;
            let(time,value)=if !crossing&&inactive_max{(u64::MAX,[u64::MAX;4])}
                else{cells.get(index+1).copied().unwrap_or((0,[0;4]))};
            assign(&mut inputs,"second_word",value);inputs.insert("second_time".into(),time);
        }
        format!("input_uint64_view_alignment_{}",start%32/8)
    };
    let execution=batch.add(&name,inputs)?;batch.apply(&execution,owner,cells);Ok(execution)
}
pub(crate) fn build_nonce_gas<'a>(all:&'a[Compiled],case:&Value,fee_fixture:&Value,
    forged_nonce:Option<u64>,forged_gas:Option<u64>)->Outcome<(Batch<'a>,Value)>{
    build_impl(all,case,fee_fixture,None,false,true,forged_nonce,forged_gas,None)
}
fn build_impl<'a>(all:&'a[Compiled],case:&Value,fee_fixture:&Value,forged_counts:Option<(u64,u64)>,exercise_prefixes:bool,
    bind_nonce_gas:bool,forged_nonce:Option<u64>,forged_gas:Option<u64>,full:Option<&FullFields>)->Outcome<(Batch<'a>,Value)>{
    let mut batch=Batch::new(all);
    let mut cells=batch.read_case(case,true)?;
    let parsed=batch.boundary.calls.pop().unwrap();assert_eq!(parsed.callee,"type2_header_sequence");
    let owner=case["owner"].as_u64().unwrap();let run=case["run"].as_u64().unwrap();let ticket=901;
    let mut request_clock=parsed.results[0];let start=parsed.results[15];let length=parsed.results[16];
    assert_eq!(request_clock,case["base_clock"].as_u64().unwrap()+14);
    let decoded=if bind_nonce_gas{
        let nonce=read_uint64(&mut batch,owner,parsed.arguments[1],parsed.results[3],parsed.results[4],request_clock,&mut cells,true)?;
        let gas=read_uint64(&mut batch,owner,parsed.arguments[1],parsed.results[9],parsed.results[10],nonce.returns[0],&mut cells,true)?;
        assert_eq!(nonce.returns,[request_clock+1,fee_fixture["inputs"]["nonce"].as_u64().unwrap()]);
        assert_eq!(gas.returns,[request_clock+2,fee_fixture["inputs"]["gas_limit"].as_u64().unwrap()]);request_clock=gas.returns[0];
        Some((nonce,gas))
    }else{None};
    let fields=if full.is_some(){
        let priority=read_uint256(&mut batch,owner,parsed.arguments[1],parsed.results[5],parsed.results[6],request_clock,&mut cells,true)?;
        let fee=read_uint256(&mut batch,owner,parsed.arguments[1],parsed.results[7],parsed.results[8],priority.returns[0],&mut cells,true)?;
        let value=read_uint256(&mut batch,owner,parsed.arguments[1],parsed.results[13],parsed.results[14],fee.returns[0],&mut cells,true)?;
        let chain=read_uint256(&mut batch,owner,parsed.arguments[1],parsed.results[1],parsed.results[2],value.returns[0],&mut cells,true)?;
        assert_eq!([priority.returns[0],fee.returns[0],value.returns[0],chain.returns[0]],
            [request_clock+1,request_clock+2,request_clock+3,request_clock+4]);
        request_clock=chain.returns[0];Some((priority,fee,value,chain))
    }else{None};
    let access=if full.is_some_and(|settings|settings.parse_access){
        let access_end=parsed.results[17].checked_add(parsed.results[18]).unwrap();
        let result=access::list(&mut batch,case,parsed.results[17],access_end,request_clock,&mut cells)?;
        let addresses=fee_fixture["inputs"]["access_addresses"].as_u64().unwrap();let keys=fee_fixture["inputs"]["access_storage_keys"].as_u64().unwrap();
        assert_eq!(result.returns,[request_clock+keys+4*addresses+1,addresses,keys]);request_clock=result.returns[0];Some(result)
    }else{None};
    let common=Inputs::from_iter([("run".into(),run),("count_ticket".into(),ticket),("input_owner".into(),owner),
        ("source_start".into(),start),("total_length".into(),length)]);
    let mut input=common.clone();input.insert("clock".into(),request_clock);
    let begin=batch.add("input_byte_count_begin_nonempty",input)?;
    let mut cursor=begin.sends[0].clone();let mut read_clocks=vec![];
    let completion=loop{
        assert_eq!(cursor.len(),11);assert_eq!(cursor[0],120);
        let(clock,index,offset,remaining,nonzero_before)=(cursor[3],cursor[6],cursor[7],cursor[8],cursor[10]);
        let last=remaining<=32-offset;let end=if last{offset+remaining}else{32};
        let(prior,data)=cells[index as usize];
        let before=prefix(&mut batch,data,offset)?;let after=prefix(&mut batch,data,end)?;
        let mut inputs=common.clone();
        for(name,value)in [("clock",clock),("source_index",index),("source_byte",offset),("remaining",remaining),
            ("nonzero_before",nonzero_before),("prior_time",prior),("prefix_before",before.returns[0]),("prefix_after",after.returns[0])]{inputs.insert(name.into(),value);}
        assign(&mut inputs,"data",data);
        let execution=batch.add(if last{"input_byte_count_final_cell"}else{"input_byte_count_more_cells"},inputs)?;
        batch.apply(&execution,owner,&mut cells);
        assert_eq!(execution.calls.len(),2);
        for(call,helper,prefix_bytes)in [(&execution.calls[0],&before,offset),(&execution.calls[1],&after,end)]{
            assert_eq!(call.callee,"input_nonzero_prefix");assert_eq!(call.arguments,[data.to_vec(),vec![prefix_bytes]].concat());assert_eq!(call.results,helper.returns);
        }
        read_clocks.push(clock);cursor=execution.sends[0].clone();
        if last{assert_eq!(cursor[0],121);break cursor;}
    };
    let completion_clock=request_clock+read_clocks.len()as u64+1;
    assert_eq!(read_clocks,(request_clock+1..completion_clock).collect::<Vec<_>>());
    assert_eq!(&completion[3..],[completion_clock,owner,start,length,
        fee_fixture["inputs"]["data_zero_bytes"].as_u64().unwrap(),fee_fixture["inputs"]["data_nonzero_bytes"].as_u64().unwrap()]);
    let(zero_count,nonzero_count)=forged_counts.unwrap_or((completion[7],completion[8]));
    let mut fee_inputs=fee_fixture["inputs"].as_object().unwrap().iter().map(|(name,value)|(name.clone(),value.as_u64().unwrap())).collect::<Inputs>();
    fee_inputs.insert("data_zero_bytes".into(),zero_count);fee_inputs.insert("data_nonzero_bytes".into(),nonzero_count);
    fee_inputs.insert("is_creation".into(),parsed.results[25]);
    if let Some((nonce,gas))=&decoded{
        fee_inputs.insert("nonce".into(),forged_nonce.unwrap_or(nonce.returns[1]));
        fee_inputs.insert("gas_limit".into(),forged_gas.unwrap_or(gas.returns[1]));
    }
    if let(Some(settings),Some((priority,maximum,_,_)))=(full,&fields){
        let actual_priority:Word=priority.returns[1..5].try_into().unwrap();
        let actual_fee:Word=maximum.returns[1..5].try_into().unwrap();
        assign(&mut fee_inputs,"priority_cap",settings.priority.unwrap_or(actual_priority));
        assign(&mut fee_inputs,"fee_cap",settings.fee.unwrap_or(actual_fee));
        fee_inputs.insert("authorization_count".into(),settings.authorization_count.unwrap_or(0));
    }
    if let Some(result)=&access{
        let(addresses,keys)=full.unwrap().access_counts.unwrap_or((result.returns[1],result.returns[2]));
        fee_inputs.insert("access_addresses".into(),addresses);fee_inputs.insert("access_storage_keys".into(),keys);
    }
    let fee=batch.add("helper_transaction_header_fee_gas",fee_inputs.clone())?;
    let price_forgery=full.is_some_and(|settings|settings.priority.is_some()||settings.fee.is_some()||settings.authorization_count.is_some()||settings.access_counts.is_some());
    if forged_counts.is_none()&&forged_nonce.is_none()&&forged_gas.is_none()&&!price_forgery{assert_eq!(serde_json::to_value(&fee.returns)?,fee_fixture["expected_results"]);}
    let arithmetic=&all[find(all,"helper_transaction_header_fee_gas")];
    let mut bound_inputs=fee_inputs.clone();bound_inputs.extend(common.clone());bound_inputs.insert("clock".into(),completion[3]);
    for(output,value)in arithmetic.source().outputs.iter().zip(&fee.returns){bound_inputs.insert(format!("checked_{}",output.name),*value);}
    let bound=batch.add("helper_transaction_header_counted_data",bound_inputs)?;
    assert_eq!(bound.returns,fee.returns);
    let funding=if let Some(settings)=full.and_then(|settings|settings.funding.as_ref()){
        assert!(access.is_some(),"funded header extends the strongest access-count source");
        let mut inputs=Inputs::from_iter([("gas".into(),fee_inputs["gas_limit"])]);
        let maximum:Word=std::array::from_fn(|i|fee_inputs[&format!("fee_cap_{i}")]);
        let effective:Word=settings.child_effective_price.unwrap_or(fee.returns[5..9].try_into().unwrap());
        let actual_value:Word=fields.as_ref().unwrap().2.returns[1..5].try_into().unwrap();
        assign(&mut inputs,"max_fee",maximum);assign(&mut inputs,"effective_price",effective);
        assign(&mut inputs,"message_value",full.unwrap().value.unwrap_or(actual_value));
        assign(&mut inputs,"balance",settings.child_balance.unwrap_or(settings.balance));
        for(prefix,price,replacement)in[("max_cost",maximum,settings.max_cost),("paid_cost",effective,settings.paid_cost)]{
            let product=batch.add("helper_gas_u32_price_u256_product",Inputs::from_iter(
                std::iter::once(("gas".into(),fee_inputs["gas_limit"]))
                    .chain(price.into_iter().enumerate().map(|(i,value)|(format!("price_{i}"),value)))))?;
            let result=replacement.map(Vec::from).unwrap_or(product.returns);
            for(i,value)in result.into_iter().enumerate(){inputs.insert(format!("{prefix}_{i}"),value);}
        }
        Some(batch.add("helper_transaction_fee_affordability_debit",inputs)?)
    }else{None};
    let mut caller=fee_inputs.clone();caller.remove("data_zero_bytes");caller.remove("data_nonzero_bytes");caller.remove("is_creation");
    caller.extend(Inputs::from_iter([("run".into(),run),("count_ticket".into(),ticket),("input_owner".into(),owner),
        ("envelope_end".into(),parsed.arguments[1]),("base_clock".into(),parsed.arguments[2])]));
    let parser=&all[find(all,"type2_header_sequence")];
    for(output,value)in parser.source().outputs.iter().zip(&parsed.results){
        caller.insert(if bind_nonce_gas&&output.name=="next_clock"{"parsed_clock_next".into()}else{result_name(&output.name)},*value);
    }
    if let Some((nonce,gas))=&decoded{caller.insert("nonce_clock_next".into(),nonce.returns[0]);caller.insert(if full.is_some(){"gas_clock_next".into()}else{"clock".into()},gas.returns[0]);}
    let mut caller_returns=fee.returns.clone();
    if let(Some(settings),Some((priority,maximum,value,chain)))=(full,&fields){
        let actual_value:Word=value.returns[1..5].try_into().unwrap();let actual_chain:Word=chain.returns[1..5].try_into().unwrap();
        let bound_value=settings.value.unwrap_or(actual_value);let bound_chain=settings.chain.unwrap_or(actual_chain);
        assign(&mut caller,"expected_chain_id",settings.expected_chain);
        assign(&mut caller,"decoded_value",bound_value);assign(&mut caller,"decoded_chain",bound_chain);
        for(name,time)in[("priority_clock_next",priority.returns[0]),("fee_clock_next",maximum.returns[0]),
            ("value_clock_next",value.returns[0]),(if access.is_some(){"chain_clock_next"}else{"clock"},chain.returns[0])]{caller.insert(name.into(),time);}
        caller_returns.extend(bound_value);caller_returns.extend(bound_chain);
    }
    if let Some(result)=&access{caller.insert("clock".into(),result.returns[0]);}
    if let Some(result)=&funding{
        assign(&mut caller,"balance",full.unwrap().funding.as_ref().unwrap().balance);
        let consumer=&all[find(all,"helper_transaction_fee_affordability_debit")];
        for(output,value)in consumer.source().outputs.iter().zip(&result.returns){caller.insert(format!("funding_{}",output.name),*value);}
        caller_returns.extend(&result.returns);
    }
    for(output,value)in arithmetic.source().outputs.iter().zip(&fee.returns){caller.insert(format!("checked_{}",output.name),*value);}
    let source_name=if funding.is_some(){"helper_type2_funded_header"}else if access.is_some(){"helper_type2_access_counted_data"}else if full.is_some(){"helper_type2_fee_value_counted_data"}else if bind_nonce_gas{"helper_type2_nonce_gas_counted_data"}else{"helper_type2_header_counted_data"};
    let source_index=find(all,source_name);
    let public_arguments=logical_arguments(&all[source_index],&caller);
    let caller_execution=batch.add(source_name,caller)?;
    assert_eq!(caller_execution.sends,vec![vec![119,run,ticket,request_clock,owner,start,length]]);
    assert_eq!(caller_execution.returns,caller_returns);
    batch.boundary.calls.push(PublicCall{callee:if funding.is_some(){"type2_funded_header".into()}else if access.is_some(){"type2_access_counted_data".into()}else if full.is_some(){"type2_fee_value_counted_data".into()}else if bind_nonce_gas{"type2_nonce_gas_counted_data".into()}else{"type2_header_counted_data".into()},arguments:public_arguments,results:caller_returns.clone()});
    batch.declare_input(case,&cells)?;
    if exercise_prefixes{
        for data in [[0;4],[u64::MAX;4],[0x8080808080808080;4],
            [0x0001007f0080ff00,0x800001ff007f0100,0x0100010001000100,0xff00000000000080]]{
            for length in 0..=32{
                let execution=prefix(&mut batch,data,length)?;
                batch.boundary.calls.push(PublicCall{callee:"input_nonzero_prefix".into(),arguments:[data.to_vec(),vec![length]].concat(),results:execution.returns});
            }
        }
    }
    if full.is_none_or(|settings|settings.expect_all_local){assert!(batch.admission.iter().all(|(_,ok)|*ok));}
    else{assert!(batch.admission.iter().any(|(_,ok)|!*ok));}
    let mut summary=json!({"request_clock":request_clock,"cell_read_clocks":read_clocks,"completion_clock":completion_clock,
        "data_start":start,"data_length":length,"actual_zero_bytes":completion[7],"actual_nonzero_bytes":completion[8],
        "bridge_zero_bytes":zero_count,"bridge_nonzero_bytes":nonzero_count,"fee_gas_results":fee.returns,
        "standalone_prefix_public_calls":if exercise_prefixes{132}else{0}});
    if let Some((nonce,gas))=&decoded{
        summary["nonce_gas_bound_to_actual_views"]=json!(true);
        summary["decoded_nonce"]=json!(nonce.returns[1]);summary["decoded_gas_limit"]=json!(gas.returns[1]);
        summary["nonce_read_clock"]=json!(114);summary["gas_read_clock"]=json!(115);
    }
    if let Some((priority,maximum,value,chain))=&fields{
        summary["priority_read_clock"]=json!(116);summary["fee_read_clock"]=json!(117);
        summary["value_read_clock"]=json!(118);summary["chain_read_clock"]=json!(119);
        summary["actual_priority_limbs"]=json!(priority.returns[1..5]);summary["actual_fee_limbs"]=json!(maximum.returns[1..5]);
        summary["actual_value_limbs"]=json!(value.returns[1..5]);summary["actual_chain_limbs"]=json!(chain.returns[1..5]);
        summary["caller_results"]=json!(caller_returns);summary["type2_authorization_count_is_literal_zero"]=json!(true);
    }
    if let Some(result)=&access{
        summary["access_payload_start"]=json!(parsed.results[17]);summary["access_payload_length"]=json!(parsed.results[18]);
        summary["actual_access_addresses"]=json!(result.returns[1]);summary["actual_access_storage_keys"]=json!(result.returns[2]);
        summary["access_clock_next"]=json!(result.returns[0]);
        summary["bound_access_addresses"]=json!(fee_inputs["access_addresses"]);summary["bound_access_storage_keys"]=json!(fee_inputs["access_storage_keys"]);
    }
    if let Some(result)=&funding{
        summary["conditional_balance"]=json!(full.unwrap().funding.as_ref().unwrap().balance);
        summary["funding_receipt_results"]=json!(result.returns);
        summary["account_balance_authenticated"]=json!(false);
    }
    Ok((batch,summary))
}

fn reject(label:&str,all:&[Compiled],frames:&Frames,boundary:&Boundary)->Outcome<Value>{
    let key=link::program(all,&counts(frames),boundary)?.with_staged_native_bypass();let proof=key.prove(frames)?;
    assert!(!key.verify(&proof),"accepted false counted header {label}");
    Ok(json!({"label":label,"generated_false_proof":true,"rejected":true,"proof_bytes":proof.len()}))
}
fn column(source:&Compiled,name:&str)->usize{source.layout().iter().find(|word|word.name.as_deref()==Some(name)).unwrap().column as usize}
fn main()->Outcome<()> {
    parallel::set_num_threads(4);parallel::init();let args=std::env::args().collect::<Vec<_>>();
    if args.len()!=6{return Err("usage: counted-replay SOURCES RLP_FIXTURE FEE_FIXTURE OUTPUT smoke|proof".into());}
    let all=word::compile_library(&std::fs::read_to_string(&args[1])?,&BTreeMap::new())?;
    let fixture:Value=serde_json::from_str(&std::fs::read_to_string(&args[2])?)?;let case=&fixture["positives"][0];
    let fees:Value=serde_json::from_str(&std::fs::read_to_string(&args[3])?)?;
    let output=Path::new(&args[4]);std::fs::create_dir_all(output)?;
    let(batch,summary)=build(&all,case,&fees[0],None,true)?;batch.balanced();
    let mut report=json!({"scope":"Actual type2 RLP data view, immutable-input byte counts and fee/gas receipt. Scalar integer decoding, access-list children/counts, chain/signature/state/prepayment/transaction validity remain separate.",
        "summary":summary,"source_bodies":all.len(),"original_raw_sha256":fixture["original_raw_sha256"],
        "inventory":all.iter().zip(&batch.frames).map(|(source,rows)|json!({"name":source.source().name,"visits":rows.len(),"primary_words_per_visit":source.witness_words()})).collect::<Vec<_>>()});
    std::fs::write(output.join("rows.json"),serde_json::to_vec_pretty(&batch.rows)?)?;
    std::fs::write(output.join("boundary.json"),serde_json::to_vec_pretty(&batch.boundary)?)?;
    if args[5]=="proof"{
        let key=link::program(&all,&counts(&batch.frames),&batch.boundary)?.with_staged_native_bypass();
        let proof=key.prove(&batch.frames)?;assert!(key.verify(&proof));std::fs::write(output.join("counted.proof"),&proof)?;
        report["positive_proof"]=json!({"accepted":true,"proof_bytes":proof.len()});let mut controls=vec![];
        let(forged,_)=build(&all,case,&fees[0],Some((3,56)),false)?;
        let mut count_forgery=reject("forged Z3/N56 with all local fee equations and public results recomputed",&all,&forged.frames,&forged.boundary)?;
        count_forgery["all_local_relations_hold"]=json!(true);controls.push(count_forgery);
        let mut frames=batch.frames.clone();let index=find(&all,"helper_type2_header_counted_data");frames[index][0][column(&all[index],"total_length")]-=1;
        controls.push(reject("forged data length after actual RLP receipt",&all,&frames,&batch.boundary)?);
        let mut frames=batch.frames.clone();let index=find(&all,"helper_input_nonzero_prefix");frames[index][0][column(&all[index],"nonzero_bytes")]+=1;
        controls.push(reject("forged prefix helper result",&all,&frames,&batch.boundary)?);
        let mut frames=batch.frames.clone();let index=find(&all,"input_byte_count_final_cell");frames[index].clear();
        controls.push(reject("missing actual final input-cell read",&all,&frames,&batch.boundary)?);
        let mut frames=batch.frames.clone();let index=find(&all,"input_byte_count_begin_nonempty");frames[index][0][column(&all[index],"count_ticket")]+=1;
        controls.push(reject("count job with a foreign ticket",&all,&frames,&batch.boundary)?);
        let mut boundary=batch.boundary.clone();boundary.resources.sends.iter_mut().find(|tuple|tuple[0]==101&&tuple[4]==1).unwrap()[8]^=1;
        controls.push(reject("changed authenticated raw envelope word",&all,&batch.frames,&boundary)?);
        let mut boundary=batch.boundary.clone();let position=arithmetic_output_position(&all,"intrinsic_gas");boundary.calls.iter_mut().find(|call|call.callee=="type2_header_counted_data").unwrap().results[position]+=1;
        controls.push(reject("changed public counted intrinsic gas",&all,&batch.frames,&boundary)?);
        report["rejection_controls"]=json!(controls);
    }else if args[5]!="smoke"{return Err("unknown mode".into());}
    std::fs::write(output.join("report.json"),serde_json::to_vec_pretty(&report)?)?;println!("{report}");Ok(())
}
fn arithmetic_output_position(all:&[Compiled],name:&str)->usize{all[find(all,"helper_transaction_header_fee_gas")].source().outputs.iter().position(|output|output.name==name).unwrap()}
