extern crate rcs;
use rcs::dsl::word;
use serde_json::json;
use std::collections::BTreeMap;
fn main()->Result<(),Box<dyn std::error::Error>>{
let data=std::fs::read_to_string("/home/codex/work/evm-message-proof-artifacts/word-chiplets/sha3-be-v1/sha3-sources.json")?;
let all=word::compile_library(&data,&BTreeMap::new())?;
let mut rows=vec![];
for source in &all { if source.source().name.starts_with("keccak_be_")||source.source().name.contains("SHA3_0x20") { rows.push(json!({"source":source.source().name,"primary_words":source.witness_words(),"arithmetic_images":source.images()?.matrix.rows.len(),"inputs":source.source().inputs.len()})); }}
assert_eq!(rows.len(),24);
std::fs::write("/home/codex/work/evm-message-proof-artifacts/word-chiplets/sha3-be-v1/source-layouts.json",serde_json::to_vec_pretty(&rows)?)?;
println!("{}",serde_json::to_string_pretty(&rows)?);Ok(())}
