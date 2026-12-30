use super::*;
type Key=(u64,u64,u64);
type State=BTreeMap<Key,(u64,[u64;4])>;
fn key(t:&[u64])->Key{(t[1],t[2],t[3])}
fn put(m:&mut Inputs,fields:&[&str],values:&[u64]){assert_eq!(fields.len(),values.len());for(k,&v)in fields.iter().zip(values){m.insert((*k).into(),v);}}
fn history_input(m:&mut Inputs,state:&State,space:u64,owner:u64,index:u64,prefix:&str,time:&str){let(t,v)=state.get(&(space,owner,index)).copied().unwrap_or((0,[0;4]));assign(m,prefix,v);m.insert(time.into(),t);}
pub fn run(all:&[Compiled])->std::result::Result<(usize,usize,usize),Box<dyn std::error::Error>>{
 let mut frames=vec![vec![];all.len()];let mut global=BTreeMap::<Vec<u64>,i32>::new();let mut total_visits=0;
 for(case,(space,source,target,length,valid,backward))in[(0,5,160,95,95,0),(0,5,13,95,95,1),(2,3,29,75,20,0),(0,0,1,7,7,1),(0,13,5,95,95,0),(2,u64::MAX,0,64,0,0)].into_iter().enumerate(){
  let owner=if space==0{7}else{6};let run=case as u64+50;let ticket=40;let clock=100;
  let mut seed=0x636f707974726163^run;let mut state=State::new();for index in 0..16{state.insert((0,7,index),(0,random(&mut seed)));state.insert((2,6,index),(0,random(&mut seed)));}
  let initial=state.clone();let mut expected=vec![];for index in 0..16{expected.extend(bytes(state[&(0,7,index)].1));}
  let source_bytes:Vec<_>=(0..16).flat_map(|i|bytes(state[&(space,owner,i)].1)).collect();
  for j in 0..length as usize{expected[target as usize+j]=if j<valid as usize{source_bytes[source as usize+j]}else{0};}
  let saved=vec![7,run,ticket,0x5b,7,3,1,1000|(2<<32)|(16<<43),32];
  let first=vec![17,run,ticket,clock,space,owner,source,7,target,length,valid,backward];
  let mut queue=std::collections::VecDeque::from([first.clone()]);let mut pending=BTreeMap::<u64,Vec<u64>>::new();let mut final_control=None;let mut visits=0;
  while let Some(t)=queue.pop_front(){
   if t[0]==18{assert!(pending.insert(t[2],t).is_none());continue}
   if t[0]==2{assert!(final_control.replace(t).is_none());continue}
   let mut m=Inputs::new();let name:String;
   match t[0]{
    17=>{put(&mut m,&["run","whole_ticket","clock","space","source_owner","source_address","target_owner","target_address","remaining","valid","backward"],&t[1..]);
     if t[9]==0{name="copy_resource_slice_done".into()}else{let boundary=if t[11]!=0{(t[8]+t[9])%32}else{t[8]%32};let available=if t[11]!=0||t[10]==0{t[9]}else{t[10]};name=if boundary==0&&available>=32{if t[10]==0{"copy_resource_dispatch_zero_bulk"}else if t[11]!=0{"copy_resource_dispatch_bulk_backward"}else{"copy_resource_dispatch_bulk_forward"}}else if t[11]!=0{"copy_resource_dispatch_fragment_backward"}else{"copy_resource_dispatch_fragment_forward"}.into();}
    },
    3=>{let p=t[6];let offset=p>>3&31;let target_index=p>>8&((1<<21)-1);let remaining=p>>29&((1<<21)-1);let space=p&7;
     put(&mut m,&["run","clock","source_owner","source_index","target_owner","ticket"],&[t[1],t[2],t[3],t[4],t[5],t[7]]);
     put(&mut m,&["space","byte_offset","target_index","remaining","backward"],&[space,offset,target_index,remaining,p>>50&1]);m.insert("packed".into(),p);
     if remaining==0{name="copy_resource_full_done".into()}else{let alias=if space==0&&t[3]==t[5]&&t[4]==target_index{"first"}else if offset!=0&&space==0&&t[3]==t[5]&&t[4]+1==target_index{"second"}else{"separate"};
      name=format!("copy_resource_full_{}_{}",if offset==0{"aligned".into()}else{format!("window_{}",offset/8)},alias);
      history_input(&mut m,&state,space,t[3],t[4],"source_first","first_time");if offset!=0{history_input(&mut m,&state,space,t[3],t[4]+1,"source_second","second_time");}if alias=="separate"{history_input(&mut m,&state,0,t[5],target_index,"target_old","target_time");}
     }
    },
    19=>{put(&mut m,&["run","ticket","clock","space","source_owner","source_index","source_offset","target_owner","target_index","target_offset","count","valid"],&t[1..]);
     let zero=t[12]==0;let active=t[7]+t[12]>32;let alias=if zero{"zero"}else if t[4]==0&&t[5]==t[8]&&t[6]==t[9]{"first"}else if active&&t[4]==0&&t[5]==t[8]&&t[6]+1==t[9]{"second"}else{"separate"};
     name=format!("copy_resource_fragment_{alias}_source_{}_target_{}",if zero{0}else{t[7]/8},t[10]/8);
     if !zero{history_input(&mut m,&state,t[4],t[5],t[6],"source_first","first_time");history_input(&mut m,&state,t[4],t[5],t[6].wrapping_add(1),"source_second","second_time");}
     if zero||alias=="separate"{history_input(&mut m,&state,0,t[8],t[9],"target_old","target_time");}
    },
    20=>{put(&mut m,&["run","ticket","clock","target_owner","target_index","remaining"],&t[1..]);name=if t[6]==0{"copy_resource_zero_done"}else{"copy_resource_zero_full"}.into();if t[6]!=0{history_input(&mut m,&state,0,t[4],t[5],"target_old","target_time");}},
    6=>{if t[2]==ticket{assert!(pending.is_empty());name="copy_resource_resume".into();put(&mut m,&["run","whole_ticket","dispatch","frame","code","pc","hot","code_size"],&saved[1..]);m.insert("completed_clock".into(),t[3]);}
     else{let p=pending.remove(&t[2]).unwrap();name="copy_resource_slice_next".into();put(&mut m,&["run","job_ticket","whole_ticket","space","source_owner","source_address","target_owner","target_address","remaining","valid","backward"],&p[1..]);m.insert("completed_clock".into(),t[3]);}},
    _=>panic!("unexpected copy channel {t:?}"),
   }
   let i=all.iter().position(|c|c.source().name==name).unwrap_or_else(||panic!("missing {name}"));let e=evaluate(&all[i],&m)?;assert!(e.admitted,"case{case} {name}: {m:?}");
   let mut local=BTreeMap::<Vec<u64>,i32>::new();for r in&e.receives{*local.entry(r.clone()).or_default()-=1;*global.entry(r.clone()).or_default()-=1;}for s in&e.sends{*local.entry(s.clone()).or_default()+=1;*global.entry(s.clone()).or_default()+=1;}
   let mut changes=BTreeMap::<Key,(Option<Vec<u64>>,Option<Vec<u64>>)>::new();for(record,count)in local{if record[0]!=1||count==0{continue}assert!(count==1||count== -1);let entry=changes.entry(key(&record)).or_default();if count<0{assert!(entry.0.replace(record).is_none())}else{assert!(entry.1.replace(record).is_none())}}
   for(k,(old,new))in changes{let old=old.unwrap();let new=new.unwrap();assert_eq!(state.get(&k).copied().unwrap_or((0,[0;4])),(old[4],old[5..9].try_into().unwrap()));assert!(new[4]>old[4]);state.insert(k,(new[4],new[5..9].try_into().unwrap()));}
   for s in&e.sends{if s[0]!=1{queue.push_back(s.clone())}}
   frames[i].push(e.frame);visits+=1;assert!(visits<100);
  }
  assert!(pending.is_empty());let final_control=final_control.unwrap();assert_eq!(&final_control[..3],&[2,0x5b,run]);assert!(final_control[3]>clock);assert_eq!(&final_control[4..],&saved[4..]);
  let result:Vec<_>=(0..16).flat_map(|i|bytes(state[&(0,7,i)].1)).collect();assert_eq!(result,expected,"connected copy case{case}");
  // The only nonhistory boundary records are the original request, saved
  // execution control and final execution control. Every internal job joins.
  for(record,count)in&global{if record[0]!=1&&record[1..].contains(&run)&&*count!=0{assert!(record==&first||record==&saved||record==&final_control,"unjoined record {record:?}: {count}");}}
  assert_eq!(global.get(&first),Some(&-1));assert_eq!(global.get(&saved),Some(&-1));assert_eq!(global.get(&final_control),Some(&1));
  for(k,(time,value))in&state{if initial[k]!=( *time,*value){assert!(global.get(&[vec![1,k.0,k.1,k.2,*time],value.to_vec()].concat()).is_some());}}
  println!("connected copy {case}: {visits} bodies, final clock {}",final_control[3]);total_visits+=visits;
 }
 let mut boundary=Boundary::default();for(record,count)in global{for _ in 0..count.unsigned_abs(){if count<0{boundary.resources.sends.push(record.clone())}else{boundary.resources.receives.push(record.clone())}}}
 let counts=frames.iter().map(|v|v.len()as u32).collect::<Vec<_>>();let program=word::link::program(all,&counts,&boundary)?;let proof=program.prove(&frames)?;assert!(program.verify(&proof));std::fs::write(".local/connected-copy.proof",&proof)?;
 let i=all.iter().position(|c|c.source().name=="copy_resource_slice_next").unwrap();
 let mut input=all[i].source().inputs.iter().map(|v|{let col=all[i].layout().iter().find(|w|w.name.as_deref()==Some(&v.name)).unwrap().column as usize;frames[i][0][col]}).collect::<Vec<_>>();
 let ticket=all[i].source().inputs.iter().position(|v|v.name=="whole_ticket").unwrap();input[ticket]^=1;let altered=all[i].evaluate(&input)?;assert!(altered.admitted);
 let mut bad=frames.clone();bad[i][0]=altered.frame;match program.prove(&bad){Ok(p)=>assert!(!program.verify(&p)),Err(_)=>()};
 Ok((proof.len(),6,total_visits))
}
