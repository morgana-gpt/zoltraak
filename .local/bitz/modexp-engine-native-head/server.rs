use rcs::programs::evm::{circuit,copy,hash_slices,integers,root_public,trie_leaf,validate};
use serde_json::{Value,json};use std::{collections::BTreeMap,io::{self,BufRead,Write}};
fn main()->Result<(),Box<dyn std::error::Error>>{
 let file=std::env::args().nth(1).unwrap();let(program,names)=circuit::compile(&std::fs::read_to_string(file)?,0)?;
 let aliases:BTreeMap<String,String>=serde_json::from_str(&std::fs::read_to_string(".local/bitz/arithmetic/aliases.json")?)?;let mut stored=BTreeMap::<String,Vec<Vec<Vec<u64>>>>::new();let mut order=Vec::<String>::new();
 println!("{}",json!({"ready":true,"components":names.len()}));io::stdout().flush()?;
 for line in io::stdin().lock().lines(){let line=line?;let command:Value=serde_json::from_str(&line)?;
  let answer=(||->Result<Value,Box<dyn std::error::Error>>{
   let op=command["op"].as_str().unwrap();if op=="drop"{let tag=command["tag"].as_str().unwrap();let list:Vec<String>=serde_json::from_value(command["names"].clone())?;let f=stored.get_mut(tag).ok_or("missing stored tag")?;for name in &list{let id=names.iter().position(|n|n==name).ok_or("missing dropped component")?;f[id].clear()}return Ok(json!({"dropped":list}))}if op=="finish"{
    let mut all=vec![vec![];names.len()];for tag in &order{if command["prefix"].as_str().is_some_and(|p|!tag.starts_with(p)){continue}if let Some(frames)=stored.get(tag){for(a,b)in all.iter_mut().zip(frames){a.extend(b.clone())}}}
    validate::local_frames(&program.source,&all)?;let m=validate::word_messages(&program.source,&all)?;
    let mut count=BTreeMap::<Vec<u64>,i64>::new();let initial:Vec<Vec<u64>>=serde_json::from_value(command["initial"].clone())?;let final_:Vec<Vec<u64>>=serde_json::from_value(command["final"].clone())?;
    for(tuples,delta)in[(m.sends.as_slice(),1),(m.receives.as_slice(),-1),(initial.as_slice(),1),(final_.as_slice(),-1)]{for t in tuples{let mut key=t.clone();key.resize(64,0);*count.entry(key).or_default()+=delta}}
    let residual:Vec<_>=count.into_iter().filter(|(_,v)|*v!=0).collect();let visits:BTreeMap<_,_>=names.iter().zip(&all).filter(|(_,f)|!f.is_empty()).map(|(n,f)|(n.clone(),f.len())).collect();
    let result=json!({"balanced":residual.is_empty(),"residual":residual,"visits":visits,"total_visits":visits.values().sum::<usize>()});
    if let Some(path)=command["frame_path"].as_str(){std::fs::write(path,serde_json::to_vec(&all)?)?;}return Ok(result)
   }
   let mut sites=vec![];let (frames,outputs,report)=match op{
    "remainder"=>{let e=rcs::programs::evm::wide_remainder::execute_json(&program,&names,&serde_json::to_string(&command["job"])?)?;(e.frames,vec![],serde_json::to_value(e.report)?)},
    "rect"=>{let e=rcs::programs::evm::wide_rect_products::execute_json(&program,&names,&serde_json::to_string(&command["job"])?)?;(e.frames,vec![],serde_json::to_value(e.report)?)},
    "rect-remainder"=>{let e=rcs::programs::evm::wide_remainder::execute_rectangular_json(&program,&names,&serde_json::to_string(&command["job"])?)?;(e.frames,vec![],serde_json::to_value(e.report)?)},
    "modexp-engine"=>{let e=rcs::programs::evm::modexp_engine::execute_json(&program,&names,&serde_json::to_string(&command["job"])?)?;(e.frames,vec![],serde_json::to_value(e.report)?)},
    "wide"=>{let e=rcs::programs::evm::wide_products::execute_json(&program,&names,&serde_json::to_string(&command["job"])?)?;(e.frames,vec![],serde_json::to_value(e.report)?)},
    "modexp"=>{let e=rcs::programs::evm::modexp::admit_json(&program,&names,&serde_json::to_string(&command["job"])?)?;(e.frames,vec![],serde_json::to_value(e.report)?)},
    "exp-job"=>{let e=rcs::programs::evm::exponentiation::execute_json(&program,&names,&serde_json::to_string(&command["job"])?)?;(e.frames,vec![],serde_json::to_value(e.report)?)},
    "run"=>{let raw_name=command["name"].as_str().unwrap();let name=aliases.get(raw_name).map(String::as_str).unwrap_or(raw_name);let id=names.iter().position(|n|n==name).ok_or("missing component")?;let args:Vec<u64>=serde_json::from_value(command["args"].clone())?;
     let override_advice:Option<Vec<u64>>=command.get("division_advice").map(|v|serde_json::from_value(v.clone())).transpose()?; let run=program.run(id as u32,&args,|_,site,context,count|{sites.push(json!({"site":site,"context":context,"count":count}));if command["override_site"].as_str()==Some(site){return serde_json::from_value(command["advice"].clone()).map_err(|_|rcs::Error::new(rcs::ErrorPath::Witness,rcs::ErrorType::MustNotHappen,"bad advice"));}if site.starts_with("evm_divrem"){if let Some(v)=&override_advice{if let Some(s)=site.strip_prefix("evm_divrem256_bucket_"){let k:usize=s.parse().unwrap();if v.len()==8{return Ok(v[..5-k].iter().chain(&v[4..4+k]).copied().collect())}}return Ok(v.clone())}}integers::witness_advice(site,context,count)})?;(run.frames,run.outputs,Value::Null)},
    "public"=>{let e=root_public::execute_json(&program,&names,&serde_json::to_string(&command["job"])?)?;(e.frames,vec![],serde_json::to_value(e.report)?)},
    "leaf"=>{let e=trie_leaf::execute_open_json(&program,&names,&serde_json::to_string(&command["job"])?)?;let mut report=serde_json::to_value(&e.report)?;let summary=&e.report.parsed_summary;let literal=summary[6]==1;let account=report["leaf_initial"]["role"]=="account";let count=if account{5}else{2};let body=if literal{"trie_leaf_decode_storage_inline".to_string()}else{format!("trie_leaf_decode_{}_buffer_{}",if account{"account"}else{"storage"},summary[13]%32)};let id=names.iter().position(|n|n==&body).ok_or("missing leaf body")?;let mut only=vec![vec![];names.len()];only[id]=e.frames[id].clone();let ports=validate::word_messages(&program.source,&only)?;let mut args=summary[1..].to_vec();if !literal{let source:Vec<_>=(0..count).map(|i|ports.receives.iter().find(|t|t.len()==9&&t[0..2]==[1,20]&&t[2]==summary[3]&&t[3]==summary[13]/32+i).cloned().ok_or("missing leaf source")).collect::<Result<_,_>>()?;for w in &source{args.extend_from_slice(&w[5..9])}for w in &source{args.push(w[4])}}if account{args.push(e.report.leaf_initial.nonce);}args.extend(e.report.leaf_initial.balance_or_storage);if account{args.extend(e.report.leaf_initial.storage_root);args.extend(e.report.leaf_initial.code_hash);}args.push(e.report.leaf_final.timestamp);args.push(1);report["leaf_inputs"]=json!(args);report["leaf_body"]=json!(body);(e.frames,vec![],report)},
    "copy"=>{let job:copy::CopyJob=serde_json::from_value(command["job"].clone())?;let run=copy::execute(&program,&names,job)?;(run.frames,vec![],serde_json::to_value(run.report)?)},
    "hash"=>{let job:hash_slices::HashJob=serde_json::from_value(command["job"].clone())?;let run=hash_slices::execute(&program,&names,job)?;(run.frames,vec![],serde_json::to_value(run.report)?)},
    _=>return Err("unknown op".into())};
   validate::local_frames(&program.source,&frames)?;let m=validate::word_messages(&program.source,&frames)?;
   let visits:BTreeMap<_,_>=names.iter().zip(&frames).filter(|(_,f)|!f.is_empty()).map(|(n,f)|(n.clone(),f.len())).collect();
   if command["store"].as_bool()!=Some(false){let tag=command["tag"].as_str().unwrap().to_owned();if !stored.contains_key(&tag){order.push(tag.clone())}stored.insert(tag,frames);}
   Ok(json!({"sends":if command["compact"].as_bool()==Some(true){vec![]}else{m.sends},"receives":if command["compact"].as_bool()==Some(true){vec![]}else{m.receives},"outputs":outputs,"id":command["name"].as_str().and_then(|n|names.iter().position(|x|x==aliases.get(n).map(String::as_str).unwrap_or(n))),"report":report,"visits":visits,"sites":sites}))
  })();match answer{Ok(result)=>println!("{}",result),Err(e)=>println!("{}",json!({"error":e.to_string()}))};io::stdout().flush()?;
 }
 Ok(())
}
