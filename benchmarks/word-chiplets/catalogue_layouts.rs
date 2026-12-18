//! Compile a direct source catalogue and report its actual physical layouts.
use rcs::dsl::word;
use serde_json::json;
use std::collections::BTreeMap;

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let args = std::env::args().skip(1).collect::<Vec<_>>();
    if args.len() != 2 {
        return Err("CATALOGUE_JSON OUTPUT_JSON".into());
    }
    let sources = word::compile_library(&std::fs::read_to_string(&args[0])?, &BTreeMap::new())?;
    let mut layouts = Vec::new();
    for source in &sources {
        let images = source.images()?;
        layouts.push(json!({"name":source.source().name,
            "primary_words":source.witness_words(),"arithmetic_image_words":images.matrix.rows.len(),
            "chiplet_invocations":source.chiplets().len(),"resource_sends":source.sends().len(),
            "resource_receives":source.receives().len(),"calls":source.source().calls.len()}));
    }
    let report = json!({"scope":"complete catalogue name/call resolution and fixed builtin image validation; no full EVM execution claim",
        "source_count":sources.len(),"layouts":layouts});
    std::fs::write(&args[1], serde_json::to_vec_pretty(&report)?)?;
    println!(
        "Compiled {} direct source bodies and their fixed-registry images",
        sources.len()
    );
    Ok(())
}
