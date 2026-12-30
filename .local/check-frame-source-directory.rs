extern crate rcs;
use rcs::dsl::word;
fn main()->Result<(),Box<dyn std::error::Error>>{
 for suffix in ["journal","frame-exit","frame-return"]{
  let sources=word::compile_library(&std::fs::read_to_string(format!(".local/word-dsl-v2-{suffix}.json"))?,&std::collections::BTreeMap::new())?;
  for source in sources{let image=source.images()?;println!("{} inputs={} primary={} images={}",source.source().name,source.source().inputs.len(),source.witness_words(),image.matrix.rows.len());}
 }
 Ok(())
}
