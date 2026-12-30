extern crate rcs;
pub use rcs::{K,E,Error,ErrorPath,ErrorType,Result,word_chiplets};
#[allow(dead_code)]
#[path="/home/codex/work/lean-agents/word-netlist-importer/src/dsl/word.rs"] mod word;
fn main()->std::result::Result<(),Box<dyn std::error::Error>>{
 let p=word::compile_library(&std::fs::read_to_string(".local/word-dsl-v2-catalogue.json")?,&std::collections::BTreeMap::new())?;
 assert_eq!(p.len(),41);
 let images=p.iter().map(|c|c.images()).collect::<rcs::Result<Vec<_>>>()?;
 let _program=word_chiplets::protocol::WordProgram::new(images,vec![0;41])?;
 println!("{} direct source bodies compile and lower into the actual seven-tag word registry",p.len());Ok(())
}
