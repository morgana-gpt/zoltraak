extern crate rcs;
use rcs::dsl::word;
fn main()->Result<(),Box<dyn std::error::Error>>{
 let old=word::compile_library(&std::fs::read_to_string(".local/word-dsl-v2-single-add.json")?,&std::collections::BTreeMap::new())?;
 let new=word::compile_library(&std::fs::read_to_string(".local/word-dsl-v2-control.json")?,&std::collections::BTreeMap::new())?;
 for previous in old {let current=new.iter().find(|p|p.source().name==previous.source().name).unwrap();assert_eq!(current.images()?,previous.images()?,"{}",previous.source().name);}
 println!("all six retained local proof programs are byte-for-byte equal as public matrix/invocation descriptions");Ok(())
}
