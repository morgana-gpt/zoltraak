//! Canonical RLP headers and type-2 field views, with actual immutable histories.
use rcs::dsl::word::{self, Compiled, Execution, link::{self,Boundary,PublicCall}};
use serde_json::{Value,json};
use std::{collections::BTreeMap,path::Path};
pub(crate) type Outcome<T> = Result<T,Box<dyn std::error::Error>>;
pub(crate) type Word = [u64;4];
pub(crate) type Inputs = BTreeMap<String,u64>;
pub(crate) type Frames = Vec<Vec<Vec<u64>>>;
const FIELD_NAMES:[&str;12]=["chain","nonce","priority","fee","gas","destination","value","data","access","parity","r","s"];
const RESULT_NAMES:[&str;5]=["payload_start","payload_length","item_end","is_list","first_payload_byte"];

fn word(data:&[u8])->Word{
    let mut result=[0;4];for(i,&byte)in data.iter().enumerate(){result[3-i/8]|=u64::from(byte)<<(8*(7-i%8));}result
}
fn assign(inputs:&mut Inputs,prefix:&str,data:Word){for(i,value)in data.into_iter().enumerate(){inputs.insert(format!("{prefix}_{i}"),value);}}
fn data(case:&Value)->Outcome<Vec<u8>>{
    let hex=case["raw"].as_str().ok_or("raw bytes")?;
    (0..hex.len()).step_by(2).map(|i|Ok(u8::from_str_radix(&hex[i..i+2],16)?)).collect()
}
fn number(case:&Value,key:&str)->u64{case[key].as_u64().unwrap_or_else(||panic!("missing {key}: {case}"))}
fn result(item:&Value)->Vec<u64>{RESULT_NAMES.iter().map(|name|number(item,name)).collect()}
fn counts(frames:&Frames)->Vec<u32>{frames.iter().map(|rows|rows.len() as u32).collect()}

pub(crate) struct Batch<'a>{all:&'a[Compiled],directory:BTreeMap<String,usize>,pub(crate) frames:Frames,pub(crate) boundary:Boundary,
    ledger:BTreeMap<Vec<u64>,i64>,pub(crate) rows:Vec<Value>,pub(crate) admission:Vec<(String,bool)>}
impl<'a> Batch<'a>{
    pub(crate) fn new(all:&'a[Compiled])->Self{Self{all,directory:all.iter().enumerate().map(|(i,c)|(c.source().name.clone(),i)).collect(),
        frames:vec![vec![];all.len()],boundary:Boundary::default(),ledger:BTreeMap::new(),rows:vec![],admission:vec![]}}
    pub(crate) fn add(&mut self,name:&str,inputs:Inputs)->Outcome<Execution>{
        let index=*self.directory.get(name).ok_or_else(||format!("missing source {name}"))?;
        let arguments=self.all[index].source().inputs.iter().map(|input|inputs.get(&input.name).copied().ok_or_else(||format!("{name}: missing {}",input.name))).collect::<Result<Vec<_>,_>>()?;
        let execution=self.all[index].evaluate(&arguments)?;
        self.admission.push((name.into(),execution.admitted));self.frames[index].push(execution.frame.clone());
        for tuple in &execution.sends{*self.ledger.entry(tuple.clone()).or_default()+=1;}
        for tuple in &execution.receives{*self.ledger.entry(tuple.clone()).or_default()-=1;}
        self.rows.push(json!({"source":name,"inputs":inputs,"outputs":execution.outputs,"admitted":execution.admitted,"receives":execution.receives,"sends":execution.sends}));
        Ok(execution)
    }
    pub(crate) fn apply(&self,execution:&Execution,owner:u64,cells:&mut[(u64,Word)]){
        for tuple in &execution.receives{if tuple[0]==1{
            assert_eq!((tuple[1],tuple[2]),(2,owner));let i=tuple[3]as usize;
            assert_eq!(cells[i],(tuple[4],tuple[5..9].try_into().unwrap()),"actual readonly input history");
        }}
        for tuple in &execution.sends{if tuple[0]==1{
            assert_eq!((tuple[1],tuple[2]),(2,owner));let i=tuple[3]as usize;
            assert_eq!(cells[i].1,tuple[5..9],"readonly data changed");
            cells[i]=(tuple[4],tuple[5..9].try_into().unwrap());
        }}
    }
    pub(crate) fn item(&mut self,case:&Value,start:u64,end:u64,clock:u64,shape:&str,cells:&mut[(u64,Word)])->Outcome<Execution>{
        let owner=number(case,"owner");let bytes=data(case)?;let index=(start/32)as usize;
        let(first_time,first_word)=cells[index];
        let(second_time,second_word)=if index+1<cells.len(){cells[index+1]}else if case["inactive_max"]==true{(u64::MAX,[u64::MAX;4])}else{(0,[0;4])};
        let mut inputs=Inputs::from_iter([("input_owner".into(),owner),("envelope_end".into(),bytes.len()as u64),
            ("item_start".into(),start),("container_end".into(),end),("clock".into(),clock),("first_time".into(),first_time),("second_time".into(),second_time)]);
        assign(&mut inputs,"first_word",first_word);assign(&mut inputs,"second_word",second_word);
        let execution=self.add(&format!("rlp_item_header_{shape}_alignment_{}",start%32/8),inputs)?;
        self.apply(&execution,owner,cells);Ok(execution)
    }
    pub(crate) fn read_case(&mut self,case:&Value,positive:bool)->Outcome<Vec<(u64,Word)>> {
        let bytes=data(case)?;let owner=number(case,"owner");let clock=number(case,"base_clock");
        let mut cells=bytes.chunks(32).map(|data|(0,word(data))).collect::<Vec<_>>();
        if case["kind"]=="type2"{
            let items=case["items"].as_array().ok_or("type2 items")?;assert_eq!(items.len(),13);
            let mut inputs=Inputs::from_iter([("input_owner".into(),owner),("envelope_end".into(),bytes.len()as u64),
                ("base_clock".into(),clock),("type_time".into(),cells[0].0)]);
            assign(&mut inputs,"type_word",cells[0].1);
            for(prefix,item)in std::iter::once("outer").chain(FIELD_NAMES).zip(items){
                for(name,value)in RESULT_NAMES.iter().zip(result(item)){inputs.insert(format!("{prefix}_{name}"),value);}
            }
            let sequence=self.add("type2_header_sequence",inputs)?;
            if positive{
                let mut expected=vec![clock+14];
                for item in &items[1..]{expected.extend([number(item,"payload_start"),number(item,"payload_length")]);}
                expected.push(u64::from(number(&items[6],"payload_length")==0));
                assert_eq!(sequence.returns,expected,"independent complete type2 field-view order");
            }
            self.apply(&sequence,owner,&mut cells);
            assert_eq!(sequence.calls.len(),13);
            for(index,item)in items.iter().enumerate(){
                let execution=self.item(case,number(item,"start"),number(item,"container_end"),clock+1+index as u64,item["shape"].as_str().unwrap(),&mut cells)?;
                let call=&sequence.calls[index];assert_eq!(call.callee,"rlp_item_header");
                assert_eq!(call.arguments,[owner,bytes.len()as u64,number(item,"start"),number(item,"container_end"),clock+1+index as u64]);
                assert_eq!(call.results,execution.returns,"actual header call result");
                if positive{assert_eq!(execution.returns,result(item));}
            }
            self.boundary.calls.push(PublicCall{callee:"type2_header_sequence".into(),arguments:vec![owner,bytes.len()as u64,clock],results:sequence.returns});
        }else{
            let start=number(case,"start");let end=number(case,"container_end");
            let execution=self.item(case,start,end,clock,case["shape"].as_str().unwrap(),&mut cells)?;
            if positive{assert_eq!(serde_json::to_value(&execution.returns)?,case["expected"]);}
            self.boundary.calls.push(PublicCall{callee:"rlp_item_header".into(),arguments:vec![owner,bytes.len()as u64,start,end,clock],results:execution.returns});
        }
        Ok(cells)
    }
    pub(crate) fn declare_input(&mut self,case:&Value,cells:&[(u64,Word)])->Outcome<()> {
        let owner=number(case,"owner");
        let run=number(case,"run");let limit=cells.len()as u64;let final_clock=number(case,"final_clock");let mut cursor=0usize;
        while cursor<cells.len(){
            let size=if cells.len()-cursor>=16{16}else{1};
            let mut inputs=Inputs::from_iter([("run".into(),run),("input_owner".into(),owner),("cursor".into(),cursor as u64),
                ("word_limit".into(),limit),("final_clock".into(),final_clock)]);
            for row in 0..size{
                let index=cursor+row;let(time,value)=cells[index];
                inputs.insert(format!("key_{row}"),index as u64);inputs.insert(format!("final_time_{row}"),time);assign(&mut inputs,&format!("data_{row}"),value);
                self.boundary.resources.sends.push([vec![101,2,run,owner,index as u64],value.to_vec()].concat());
            }
            self.add(&format!("declare_immutable_input_{size}"),inputs)?;cursor+=size;
        }
        self.add("declare_immutable_input_anchor",Inputs::from_iter([("run".into(),run),("input_owner".into(),owner),
            ("final_cursor".into(),limit),("word_limit".into(),limit),("final_clock".into(),final_clock)]))?;
        self.boundary.resources.sends.push(vec![110,run,owner,limit,final_clock]);
        Ok(())
    }
    fn case(&mut self,case:&Value,positive:bool)->Outcome<()> {
        let cells=self.read_case(case,positive)?;
        self.declare_input(case,&cells)
    }
    pub(crate) fn balanced(&self){
        let mut ledger=self.ledger.clone();
        for tuple in &self.boundary.resources.sends{*ledger.entry(tuple.clone()).or_default()+=1;}
        for tuple in &self.boundary.resources.receives{*ledger.entry(tuple.clone()).or_default()-=1;}
        ledger.retain(|_,count|*count!=0);assert!(ledger.is_empty(),"unmatched input histories: {ledger:?}");
    }
    fn rejected(&self,label:&str)->Outcome<Value>{
        let key=link::program(self.all,&counts(&self.frames),&self.boundary)?.with_staged_native_bypass();
        let proof=key.prove(&self.frames)?;assert!(!key.verify(&proof),"accepted {label}");
        Ok(json!({"label":label,"generated_false_proof":true,"rejected":true,"proof_bytes":proof.len(),
            "failed_local_sources":self.admission.iter().filter(|(_,ok)|!*ok).map(|(name,_)|name).collect::<Vec<_>>()}))
    }
}

fn main()->Outcome<()> {
    parallel::set_num_threads(4);parallel::init();let args=std::env::args().collect::<Vec<_>>();
    if args.len()!=5{return Err("usage: replay SOURCES FIXTURES OUTPUT smoke|proof".into());}
    let output=Path::new(&args[3]);std::fs::create_dir_all(output)?;
    let all=word::compile_library(&std::fs::read_to_string(&args[1])?,&BTreeMap::new())?;
    let fixture:Value=serde_json::from_str(&std::fs::read_to_string(&args[2])?)?;
    let positives=fixture["positives"].as_array().unwrap();let negatives=fixture["negatives"].as_array().unwrap();
    let mut batch=Batch::new(&all);for case in positives{batch.case(case,true)?;}batch.balanced();
    assert!(batch.admission.iter().all(|(_,ok)|*ok));
    let inventory=all.iter().zip(&batch.frames).map(|(source,rows)|json!({"name":source.source().name,"visits":rows.len(),"primary_words_per_visit":source.witness_words()})).collect::<Vec<_>>();
    std::fs::write(output.join("positive-rows.json"),serde_json::to_vec_pretty(&batch.rows)?)?;
    std::fs::write(output.join("positive-boundary.json"),serde_json::to_vec_pretty(&batch.boundary)?)?;
    let mut report=json!({"scope":fixture["scope"],"positive_cases":positives.len(),"negative_cases":negatives.len(),"inventory":inventory,
        "source_bodies":all.len(),"original_raw_sha256":fixture["original_raw_sha256"],"original_type2_result":fixture["original_type2_result"],
        "corpus_vector_sha256":fixture["corpus_vector_sha256"],"actual_input_histories_closed":true,"mode":args[4]});
    if args[4]=="proof"{
        let key=link::program(&all,&counts(&batch.frames),&batch.boundary)?.with_staged_native_bypass();
        let proof=key.prove(&batch.frames)?;assert!(key.verify(&proof));std::fs::write(output.join("positive.proof"),&proof)?;
        report["positive_proof"]=json!({"accepted":true,"proof_bytes":proof.len()});
        let mut rejected=vec![];
        for case in negatives{
            let mut bad=Batch::new(&all);bad.case(case,false)?;bad.balanced();
            assert!(bad.admission.iter().any(|(_,ok)|!*ok),"negative has no failed source: {}",case["label"]);
            rejected.push(bad.rejected(case["label"].as_str().unwrap())?);
        }
        // Locally valid source advice cannot replace the authenticated input bytes.
        let mut false_fact=Batch::new(&all);false_fact.case(&positives[0],true)?;
        false_fact.boundary.resources.sends.iter_mut().find(|tuple|tuple[0]==101&&tuple[4]==0).unwrap()[8]^=1<<56;
        rejected.push(false_fact.rejected("changed admitted envelope byte")?);
        let mut false_view=Batch::new(&all);false_view.case(&positives[0],true)?;
        false_view.boundary.calls[0].results[16]-=1;
        rejected.push(false_view.rejected("changed public data field length")?);
        report["rejection_controls"]=json!(rejected);
    }else if args[4]!="smoke"{return Err("unknown mode".into());}
    std::fs::write(output.join("report.json"),serde_json::to_vec_pretty(&report)?)?;
    println!("{}",report);Ok(())
}
