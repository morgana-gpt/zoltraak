mod generated{include!("../../generated.rs");}
mod cached{include!("../../generated_cached.rs");}
use zoltraak_witness_runtime::{NativeHost,NativeError,cached::Event};
#[derive(Default)]struct Host(Vec<Vec<Vec<u64>>>);
impl NativeHost for Host {
 type Error=NativeError;
 fn advice(&mut self,_:u32,_:&'static str,_:&[u64],_:&mut[u64])->Result<(),NativeError>{panic!("no advice")}
 fn external(&mut self,_:u32,_:u32,_:&[u64],_:&mut[u64])->Result<(),NativeError>{panic!("no external")}
 fn push_frame(&mut self,id:u32,frame:Vec<u64>){self.0[id as usize].push(frame);}
}
fn main(){
 let expected:Vec<serde_json::Value>=serde_json::from_str(&std::fs::read_to_string(".local/u32-packing/expected.json").unwrap()).unwrap();
 let mut cached_cases=0;
 for case in &expected{
  let id=case["id"].as_u64().unwrap();
  let args:Vec<u64>=case["arguments"].as_array().unwrap().iter().map(|v|v.as_u64().unwrap()).collect();
  let mut host=Host(vec![vec![];11]);
  let outputs=match id{
   0=>generated::witness_sha256_compress(&mut host,args.as_slice().try_into().unwrap()).unwrap().to_vec(),
   1=>generated::witness_ripemd160_compress(&mut host,args.as_slice().try_into().unwrap()).unwrap().to_vec(),
   9=>generated::witness_boundaries(&mut host,args.as_slice().try_into().unwrap()).unwrap().to_vec(),
   _=>unreachable!(),
  };
  assert_eq!(serde_json::json!(outputs),case["outputs"]);
  assert_eq!(serde_json::json!(host.0),case["frames"]);
  if id==9{
   let mut component=cached::Component::new(args.as_slice().try_into().unwrap());
   let mut host=Host(vec![vec![];11]);
   let mut outputs=vec![None;7];let mut replied=false;let mut committed=false;
   loop{
    let events=component.advance().unwrap();
    if events.is_empty(){break;}
    for event in events{match event{
     Event::Call{target,arguments,reply,reply_words}=>{
      assert_eq!(target,10);assert_eq!(reply_words,1);assert!(!replied);assert!(!committed);
      let result=generated::witness_identity(&mut host,arguments.as_slice().try_into().unwrap()).unwrap();
      component.supply(reply,&result).unwrap();replied=true;
     },
     Event::ReturnedWord{index,value}=>{assert!(outputs[index].replace(value).is_none());},
     Event::CommittedFrame{component,words}=>{assert_eq!(component,9);assert!(replied);assert!(!committed);committed=true;host.push_frame(component,words);},
     Event::Advice{..}=>unreachable!(),
    }}
   }
   assert!(committed);
   let outputs:Vec<_>=outputs.into_iter().map(Option::unwrap).collect();
   assert_eq!(serde_json::json!(outputs),case["outputs"]);
   assert_eq!(serde_json::json!(host.0),case["frames"]);
   cached_cases+=1;
  }
 }
 println!("{}",serde_json::json!({"recursive_aot_cases":expected.len(),"cached_aot_boundary_cases":cached_cases,"outputs_and_frames_identical":true}));
}
