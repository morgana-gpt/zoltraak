use rcs::description::{AffineBit,Relation,WordSource};
use serde_json::json;
use std::collections::BTreeSet;
fn normalize(word:&WordSource)->Vec<AffineBit>{
 (0..64).map(|index|{let mut bit=word.bit(index);bit.terms.sort_unstable();
  let mut terms=Vec::new();for term in bit.terms{if terms.last()==Some(&term){terms.pop();}else{terms.push(term);}}
  AffineBit{constant:bit.constant,terms}
 }).collect()
}
fn constant(word:&[AffineBit])->Option<u64>{
 word.iter().enumerate().try_fold(0,|value,(bit,form)|form.terms.is_empty().then_some(value|(u64::from(form.constant)<<bit)))
}
fn word_columns(word:&WordSource,columns:&mut BTreeSet<u32>){match word{
 WordSource::Witness(index)=>{columns.insert(*index);},
 WordSource::Affine(bits)=>{for bit in bits{columns.extend(bit.terms.iter().map(|index|index/64));}},
 WordSource::Constant(_)=>(),
}}
fn main()->Result<(),Box<dyn std::error::Error>>{
 let args:Vec<_>=std::env::args().skip(1).collect();
 let source=std::fs::read_to_string(&args[0])?;
 let(program,names)=rcs::programs::evm::circuit::compile(&source,0)?;drop(source);
 let visits:Vec<usize>=if let Some(path)=args.get(1){let witness:serde_json::Value=serde_json::from_str(&std::fs::read_to_string(path)?)?;witness["frames"].as_array().unwrap().iter().map(|frames|frames.as_array().unwrap().len()).collect()}else{vec![0;names.len()]};
 assert_eq!(visits.len(),names.len());
 let(mut total_pairs,mut total_words,mut total_columns,mut dynamic_words,mut dynamic_columns)=(0,0,0,0,0);
 let mut matches=Vec::new();let mut native_skipped=0;
 for(id,component)in program.source.components.iter().enumerate(){
  if program.kernel(id as u32).is_err(){native_skipped+=1;continue;}
  let normalized_left:Vec<_>=component.left.iter().map(|tuple|tuple.iter().map(normalize).collect::<Vec<_>>()).collect();
  let normalized_right:Vec<_>=component.right.iter().map(|tuple|tuple.iter().map(normalize).collect::<Vec<_>>()).collect();
  let mut removed_left=vec![false;component.left.len()];let mut removed_right=vec![false;component.right.len()];let mut pairs=Vec::new();let mut words=0;
  for(left,tuple)in normalized_left.iter().enumerate(){
   if let Some(right)=normalized_right.iter().enumerate().position(|(right,other)|!removed_right[right]&&other==tuple){
    removed_left[left]=true;removed_right[right]=true;words+=2*tuple.len();
    pairs.push(json!({"left":left,"right":right,"words_each":tuple.len(),"tag":tuple.first().and_then(|word|constant(word)),"own_call_receipt":tuple.len()>1&&constant(&tuple[0])==Some(0)&&constant(&tuple[1])==Some(id as u64),"raw_equal":component.left[left]==component.right[right]}));
   }
  }
  if pairs.is_empty(){continue;}
  let mut protected=BTreeSet::new();
  if let Some(rows)=component.local_r1cs(){for form in rows.left.iter().chain(&rows.right).chain(&rows.add){protected.extend(form.terms.iter().map(|index|index/64));}}
  let field_rows=match &component.relation{Relation::FieldR1cs{rows}=>Some((rows,0)),Relation::MixedR1cs{rows,boolean_words,..}=>Some((rows,*boolean_words)),_=>None};
  if let Some((rows,prefix))=field_rows{for form in rows.iter().flatten(){for &(index,_)in &form.terms{protected.insert(if index<prefix*64{index/64}else{prefix+index-prefix*64});}}}
  for block in &component.subcircuits{protected.extend(block.first_word..block.first_word+(1<<block.log_words));}
  let mut before=protected.clone();let mut after=protected;
  for(side,removed)in[(&component.left,&removed_left),(&component.right,&removed_right)]{for(tuple,&remove)in side.iter().zip(removed){for word in tuple{word_columns(word,&mut before);if !remove{word_columns(word,&mut after);}}}}
  let freed:Vec<_>=before.difference(&after).copied().collect();
  total_pairs+=pairs.len();total_words+=words;total_columns+=freed.len();dynamic_words+=visits[id]*words;dynamic_columns+=visits[id]*freed.len();
  matches.push(json!({"id":id,"name":names[id],"visits":visits[id],"pairs":pairs,"saved_port_words":words,"columns_used_only_in_cancelled_pairs":freed,"authored_boxes":component.subcircuits.len(),"witness_words":component.witness_words}));
 }
 println!("{}",serde_json::to_string_pretty(&json!({"components":names.len(),"native_or_external_skipped":native_skipped,"matched_components":matches.len(),"matched_pairs":total_pairs,"saved_static_port_words":total_words,"columns_used_only_in_cancelled_pairs":total_columns,"saved_sample_port_words":dynamic_words,"sample_columns_used_only_in_cancelled_pairs":dynamic_columns,"normalization":"exact tuple length; expand word sources to 64 canonical Boolean affine bits; parity-combine duplicate terms; no runtime specialization or trailing-zero trim","matches":matches}))?);
 Ok(())
}
