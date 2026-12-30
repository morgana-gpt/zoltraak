pub use rcs::word_chiplets;
pub use rcs::{Error, ErrorPath, ErrorType, K, Result};
#[path = "/home/codex/work/lean-agents/word-arithmetic-migration/.local/kv_word_current.rs"]
mod word;
use std::collections::BTreeMap;
use word::link::{self, Boundary};
use word::*;
type Outcome<T> = std::result::Result<T, Box<dyn std::error::Error>>;
type Inputs = BTreeMap<String, u64>;
type Word = [u64; 4];
const EPOCH: u64 = u64::MAX;
const SCOPE: u64 = (1 << 31) - 1;
const OWNER: [u64; 3] = [17, 18, u32::MAX as u64];
fn lit(value: u64) -> Expr { Expr { constant: value, terms: vec![] } }
fn var(name: &str) -> Expr { Expr { constant: 0, terms: vec![Term { register: name.into(), coefficient: 1 }] } }
fn named(name: impl Into<String>) -> NamedWord { NamedWord { name: name.into(), role: "Conditional provider fixture word".into() } }
fn limbs(m: &mut Inputs, prefix: &str, value: Word) { for (i, limb) in value.into_iter().enumerate() { m.insert(format!("{prefix}_{i}"), limb); } }
fn keys() -> Vec<Word> { let mut r=(0..15).map(|x| [x,0,0,0]).collect::<Vec<_>>(); r.push([0,1,0,0]);r.push([u64::MAX;4]);r }
fn common(original: bool, anchor: bool) -> Inputs {
    let mut m=Inputs::from_iter([
        ("run".into(),3),("owner_low".into(),OWNER[0]),("owner_middle".into(),OWNER[1]),("owner_high".into(),OWNER[2]),
        ("initial_clock".into(),if original {15}else{10}),("final_clock".into(),100),
        (if original {"transaction_scope"}else{"persistent_epoch"}.into(),if original {SCOPE}else{EPOCH}),
        ("transaction_start_epoch".into(),EPOCH),
        (if anchor {"final_seen"}else{"seen"}.into(),u64::from(anchor)),
    ]);
    limbs(&mut m, if anchor {"final_key"}else{"previous_key"},if anchor {[u64::MAX;4]}else{[0;4]}); m
}
fn writer_source() -> Source {
    let mut inputs=["owner_low","owner_middle","owner_high","persistent_epoch","previous_time","clock"].into_iter().map(named).collect::<Vec<_>>();
    for prefix in ["key","previous","next"] { for i in 0..4 { inputs.push(named(format!("{prefix}_{i}"))); } }
    let endpoint=|timestamp: &str, value: &str| {
        let mut t=vec![lit(1),lit(11),var("owner_low"),var("owner_middle"),var("owner_high"),var("persistent_epoch")];
        for i in 0..4 {t.push(var(&format!("key_{i}")));}
        t.push(var(timestamp));for i in 0..4 {t.push(var(&format!("{value}_{i}")));} t
    };
    Source { schema_version:2,name:"conditional_fixture_persistent_write".into(),inputs,
        instructions:vec![Instruction { results:vec![named("time_difference")], operation:Operation::Sub64 {left:var("previous_time"),right:var("clock"),borrow_out:Some(true)}}],
        assertions:vec![Assertion::Range {value:var("owner_high"),bits:32}], outputs:vec![],
        receives:vec![endpoint("previous_time","previous")],sends:vec![endpoint("clock","next")],
        callable:None,calls:vec![],returns:vec![] }
}
fn find(all: &[Compiled], name: &str) -> usize { all.iter().position(|c|c.source().name==name).unwrap() }
fn evaluate(c: &Compiled,m: &Inputs)->Result<Execution> {c.evaluate(&c.source().inputs.iter().map(|w|*m.get(&w.name).unwrap_or_else(||panic!("{} missing {}",c.source().name,w.name))).collect::<Vec<_>>())}
#[derive(Clone)]
struct Visit { component: usize, inputs: Inputs, execution: Execution }
fn append(all:&[Compiled],visits:&mut Vec<Visit>,name:&str,m:Inputs)->Outcome<()> {let component=find(all,name);let execution=evaluate(&all[component],&m)?;assert!(execution.admitted,"{name}: {m:?}");visits.push(Visit{component,inputs:m,execution});Ok(())}
fn frames(all:&[Compiled],visits:&[Visit])->Vec<Vec<Vec<u64>>>{let mut frames=vec![vec![];all.len()];for v in visits {frames[v.component].push(v.execution.frame.clone());}frames}
fn boundary()->Boundary {let mut b=Boundary::default();for (kind,scope,initial,parameter) in [(11,EPOCH,10,1),(15,SCOPE,15,EPOCH)] {let mut t=vec![111,kind,3];t.extend(OWNER);t.extend([scope,initial,100,parameter]);b.resources.sends.push(t);}b}
fn fixture(all:&[Compiled],value:Word)->Outcome<Vec<Visit>> {
    let mut visits=vec![];
    for original in [false,true] {
        let family=if original {"original_snapshot"}else{"fresh_zero_persistent_kv"};
        append(all,&mut visits,&format!("declare_{family}_anchor"),common(original,true))?;
        let keys=keys();for (start,count) in [(0usize,16usize),(16,1)] {
            let mut m=common(original,false);m.insert("seen".into(),u64::from(start!=0));limbs(&mut m,"previous_key",if start==0 {[0;4]}else{keys[start-1]});
            for row in 0..count {let key=keys[start+row];limbs(&mut m,&format!("key_{row}"),key);
                m.insert(format!("final_time_{row}"),if original {15}else if start+row==16 {20}else{15});
                if original {m.insert(format!("persistent_time_{row}"),10);limbs(&mut m,&format!("snapshot_value_{row}"),[0;4]);}
                else {limbs(&mut m,&format!("final_value_{row}"),if start+row==16 {value}else{[0;4]});}
            }
            append(all,&mut visits,&format!("declare_{family}_{count}"),m)?;
        }
    }
    let mut m=common(false,false);m.insert("previous_time".into(),15);m.insert("clock".into(),20);limbs(&mut m,"key",[u64::MAX;4]);limbs(&mut m,"previous",[0;4]);limbs(&mut m,"next",value);
    append(all,&mut visits,"conditional_fixture_persistent_write",m)?;
    Ok(visits)
}
fn verify_proof(all:&[Compiled],visits:&[Visit],b:&Boundary)->Outcome<Vec<u8>> {
    let f=frames(all,visits);let p=link::program(all,&f.iter().map(|v|v.len() as u32).collect::<Vec<_>>(),b)?;let proof=p.prove(&f)?;assert!(p.verify(&proof));Ok(proof)
}
fn reject(all:&[Compiled],visits:&[Visit],b:&Boundary)->Outcome<bool> {
    let f=frames(all,visits);let p=link::program(all,&f.iter().map(|v|v.len() as u32).collect::<Vec<_>>(),b)?;
    if let Ok(proof)=p.prove(&f) {assert!(!p.verify(&proof));Ok(true)}else{Ok(false)}
}
fn mutate(all:&[Compiled],visits:&[Visit],name:&str,change:impl FnOnce(&mut Inputs))->Outcome<Vec<Visit>> {
    let mut out=visits.to_vec();let v=out.iter_mut().find(|v|all[v.component].source().name==name).unwrap();change(&mut v.inputs);v.execution=evaluate(&all[v.component],&v.inputs)?;assert!(v.execution.admitted,"forgery must be locally valid");Ok(out)
}
fn main()->Outcome<()> {
    parallel::set_num_threads(4);parallel::init();
    let sources:Vec<Source>=serde_json::from_str(&std::fs::read_to_string(".local/kv-fresh-zero-sources.json")?)?;
    let old:Vec<Source>=serde_json::from_str(&std::fs::read_to_string(".local/kv-sources-before-fresh-zero.json")?)?;
    assert_eq!(sources.len(),15);assert_eq!(&sources[..12],old.as_slice());
    let mut selected=sources.iter().filter(|s|s.name.contains("fresh_zero_persistent_kv")||s.name.contains("original_snapshot")).cloned().collect::<Vec<_>>();selected.push(writer_source());
    std::fs::write(".local/kv-fresh-zero-program-sources.json",serde_json::to_string_pretty(&selected)?)?;
    let all=compile_library(&serde_json::to_string(&selected)?,&BTreeMap::new())?;
    let whole=compile_library(&serde_json::to_string(&sources)?,&BTreeMap::new())?;
    let layouts=whole.iter().map(|c| {serde_json::json!({"name":c.source().name,"primary_words":c.layout().len(),"arithmetic_image_words":c.chiplets().iter().map(|x|x.ports.len()).sum::<usize>(),"source_inputs":c.source().inputs.len(),"receives":c.source().receives.len(),"sends":c.source().sends.len()})}).collect::<Vec<_>>();
    std::fs::write(".local/kv-fresh-zero-layouts.json",serde_json::to_string_pretty(&layouts)?)?;
    for source in sources.iter().filter(|s|s.name.contains("fresh_zero_persistent_kv")) {assert!(!source.inputs.iter().any(|w|w.name.starts_with("initial_value_")));assert!(!source.sends.iter().any(|t|t[0]==lit(111)));assert!(!source.receives.iter().any(|t|t[0]==lit(101)));}
    let owner=word::kv::Owner160 {low:OWNER[0],middle:OWNER[1],high:OWNER[2]};let entry=[word::kv::PersistentEntry {key:[u64::MAX;4],initial_value:[0;4],final_value:[7;4]}];
    let admitted=word::kv::from_admitted(&[word::kv::PersistentScope {run:3,owner,persistent_epoch:EPOCH,initial_clock:10,final_clock:100,entries:&entry}],&[])?;
    assert!(admitted.resources.sends.iter().filter(|t|t[0]==111).all(|t|t[9]==0));assert!(matches!(admitted.scopes[0].parameter,word::kv::DeclarationParameter::PersistentInitialization(word::kv::PersistentInitialization::FactBacked)));
    let visits=fixture(&all,[7,8,9,10])?;let b=boundary();
    let mut net=BTreeMap::<Vec<u64>,i64>::new();for v in &visits {for t in &v.execution.receives {*net.entry(t.clone()).or_default()-=1;}for t in &v.execution.sends {*net.entry(t.clone()).or_default()+=1;}}for t in &b.resources.sends {*net.entry(t.clone()).or_default()+=1;}assert!(net.values().all(|n|*n==0));
    let proof=verify_proof(&all,&visits,&b)?;std::fs::write(".local/kv-fresh-zero.proof",&proof)?;
    let alternate=fixture(&all,[1,2,3,4])?;let alternate_proof=verify_proof(&all,&alternate,&b)?;std::fs::write(".local/kv-fresh-zero-private-final.proof",&alternate_proof)?;
    let mut negatives=0;let mut generated=0;
    let mut missing=b.clone();missing.resources.sends.remove(0);generated+=usize::from(reject(&all,&visits,&missing)?);negatives+=1;
    let mut wrong_mode=b.clone();wrong_mode.resources.sends[0][9]=0;generated+=usize::from(reject(&all,&visits,&wrong_mode)?);negatives+=1;
    let mut wrong_epoch=b.clone();wrong_epoch.resources.sends[0][6]-=1;generated+=usize::from(reject(&all,&visits,&wrong_epoch)?);negatives+=1;
    let fake_previous=mutate(&all,&visits,"conditional_fixture_persistent_write",|m|limbs(m,"previous",[5;4]))?;generated+=usize::from(reject(&all,&fake_previous,&b)?);negatives+=1;
    let fake_snapshot=mutate(&all,&visits,"declare_original_snapshot_1",|m|limbs(m,"snapshot_value_0",[5;4]))?;generated+=usize::from(reject(&all,&fake_snapshot,&b)?);negatives+=1;
    let fake_final=mutate(&all,&visits,"declare_fresh_zero_persistent_kv_1",|m|limbs(m,"final_value_0",[5;4]))?;generated+=usize::from(reject(&all,&fake_final,&b)?);negatives+=1;
    let mut duplicate=visits.clone();duplicate.push(visits[0].clone());generated+=usize::from(reject(&all,&duplicate,&b)?);negatives+=1;
    let mut native=0;
    for (name, changes) in [
        ("declare_fresh_zero_persistent_kv_anchor",vec![("owner_high",1u64<<32)]),
        ("declare_fresh_zero_persistent_kv_anchor",vec![("final_clock",9)]),
        ("declare_fresh_zero_persistent_kv_1",vec![("final_time_0",9)]),
        ("declare_fresh_zero_persistent_kv_1",vec![("final_time_0",101)]),
        ("declare_fresh_zero_persistent_kv_1",vec![("key_0_0",0),("key_0_1",0),("key_0_2",0),("key_0_3",0)]),
        ("declare_fresh_zero_persistent_kv_16",vec![("key_1_0",0)]),
    ] {let v=visits.iter().find(|v|all[v.component].source().name==name).unwrap();let mut m=v.inputs.clone();for (key,value) in changes {m.insert(key.into(),value);}assert!(!evaluate(&all[v.component],&m)?.admitted);native+=1;}
    let summary=serde_json::json!({"production_provider_sources":15,"new_fresh_zero_sources":3,"prior_twelve_source_json_records_identical":true,"new_bodies_all_exercised":true,"keys":17,"complete_conditional_whir_proofs_accepted":2,"proof_bytes":proof.len(),"alternate_private_final_proof_bytes":alternate_proof.len(),"fresh_forged_proofs_rejected":negatives,"false_proofs_generated_and_rejected":generated,"native_source_guard_rejections":native,"admitted_persistent_mode":0,"external_history_endpoints":0,"owned_conditional_authorities":2,"scope":"Conditional owned fresh-epoch demand plus authorized original snapshot; actual persistent timeline starts at literal zero, reads into original and reaches private final values through an explicit fixture write. No allocation/reset/CREATE/settlement or state-root authentication producer is established."});
    std::fs::write(".local/kv-fresh-zero-validation.json",serde_json::to_string_pretty(&summary)?)?;println!("{}",serde_json::to_string_pretty(&summary)?);Ok(())
}
