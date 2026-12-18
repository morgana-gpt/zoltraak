//! Deterministic receipt generation; validity is enforced by the actual DSL bodies.
use super::rlp::{Batch,Inputs,Word,Outcome};
use rcs::dsl::word::Execution;
use serde_json::Value;

fn common(case:&Value,cursor:u64,end:u64,clock:u64)->Inputs{
    Inputs::from_iter([("input_owner".into(),case["owner"].as_u64().unwrap()),
        ("envelope_end".into(),case["raw"].as_str().unwrap().len()as u64/2),
        ("cursor".into(),cursor),("container_end".into(),end),("clock".into(),clock)])
}
fn results(input:&mut Inputs,prefix:&str,result:&Execution){
    for(name,value)in["payload_start","payload_length","item_end","is_list","first_payload_byte"].into_iter().zip(&result.returns){
        input.insert(format!("{prefix}_{name}"),*value);
    }
}
fn header(batch:&mut Batch<'_>,case:&Value,start:u64,end:u64,clock:u64,cells:&mut[(u64,Word)])->Outcome<Execution>{
    let raw=case["raw"].as_str().unwrap();let index=usize::try_from(start)?;
    let byte=u8::from_str_radix(raw.get(index*2..index*2+2).ok_or("fixture header outside actual image")?,16)?;
    let shape=if byte<128{"singleton"}else if byte<184||(192..248).contains(&byte){"short"}else{"long"};
    batch.item(case,start,end,clock,shape,cells)
}
fn keys(batch:&mut Batch<'_>,case:&Value,cursor:u64,end:u64,clock:u64,cells:&mut[(u64,Word)],budget:usize)->Outcome<Execution>{
    if budget==0{return Err("fixture recursion budget exhausted".into());}
    let mut input=common(case,cursor,end,clock);
    // For malformed trailing/missing items, a mismatched empty receipt remains
    // a finite invalid witness. It is never accepted as a parsing predicate.
    if cursor>=end{return batch.add("type2_access_keys_empty",input);}
    let item=header(batch,case,cursor,end,clock,cells)?;
    let next=item.returns[2];if next<=cursor{return Err("nonadvancing fixture header".into());}
    let tail=keys(batch,case,next,end,clock.wrapping_add(1),cells,budget-1)?;
    results(&mut input,"key",&item);input.insert("tail_clock_next".into(),tail.returns[0]);
    input.insert("tail_key_count".into(),tail.returns[1]);batch.add("type2_access_keys_more",input)
}
fn entry(batch:&mut Batch<'_>,case:&Value,cursor:u64,end:u64,clock:u64,cells:&mut[(u64,Word)],budget:usize)->Outcome<Execution>{
    let mut input=common(case,cursor,end,clock);
    let item=header(batch,case,cursor,end,clock,cells)?;
    let address=header(batch,case,item.returns[0],item.returns[2],clock.wrapping_add(1),cells)?;
    let key_list=header(batch,case,address.returns[2],item.returns[2],clock.wrapping_add(2),cells)?;
    let tail=keys(batch,case,key_list.returns[0],key_list.returns[2],clock.wrapping_add(3),cells,budget)?;
    results(&mut input,"entry",&item);results(&mut input,"address",&address);results(&mut input,"keys",&key_list);
    input.insert("keys_clock_next".into(),tail.returns[0]);input.insert("key_count".into(),tail.returns[1]);
    batch.add("type2_access_entry",input)
}
fn list_inner(batch:&mut Batch<'_>,case:&Value,cursor:u64,end:u64,clock:u64,cells:&mut[(u64,Word)],budget:usize)->Outcome<Execution>{
    if budget==0{return Err("fixture recursion budget exhausted".into());}
    let mut input=common(case,cursor,end,clock);
    if cursor>=end{return batch.add("type2_access_list_empty",input);}
    let item=entry(batch,case,cursor,end,clock,cells,budget)?;
    let next=item.returns[0];if next<=cursor{return Err("nonadvancing fixture entry".into());}
    let tail=list_inner(batch,case,next,end,item.returns[1],cells,budget-1)?;
    for(name,value)in[("entry_end",next),("entry_clock_next",item.returns[1]),("entry_key_count",item.returns[2]),
        ("tail_clock_next",tail.returns[0]),("tail_address_count",tail.returns[1]),("tail_key_count",tail.returns[2])]{input.insert(name.into(),value);}
    batch.add("type2_access_list_more",input)
}
pub(crate) fn list(batch:&mut Batch<'_>,case:&Value,cursor:u64,end:u64,clock:u64,cells:&mut[(u64,Word)])->Outcome<Execution>{
    list_inner(batch,case,cursor,end,clock,cells,4096)
}
