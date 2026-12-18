//! Exact compiler-compatibility snapshot for an existing source catalogue.
use rcs::dsl::word;
use serde_json::json;
use std::collections::BTreeMap;

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let arguments = std::env::args().collect::<Vec<_>>();
    let compiled = word::compile_library(
        &std::fs::read_to_string(&arguments[1])?,
        &BTreeMap::new(),
    )?;
    let records = compiled
        .iter()
        .map(|component| {
            Ok(json!({
                "name": component.source().name,
                "images": component.images()?,
                "layout": component.layout().iter().map(|word| json!({
                    "name": word.name,
                    "role": word.role,
                    "column": word.column,
                    "auxiliary_kind": format!("{:?}", word.auxiliary_kind),
                })).collect::<Vec<_>>(),
            }))
        })
        .collect::<rcs::Result<Vec<_>>>()?;
    std::fs::write(&arguments[2], serde_json::to_vec(&records)?)?;
    println!("{} source layouts and image matrices exported", records.len());
    Ok(())
}
