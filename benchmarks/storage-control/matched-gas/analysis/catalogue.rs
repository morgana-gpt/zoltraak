//! Read-only metadata extraction from the frozen source compiler and bridge.
use rcs::programs::evm::{circuit, message_proof::MessageProofBridge};
use rcs::description::Relation;
use serde_json::json;

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let args: Vec<_> = std::env::args().collect();
    let (program, mut names) = circuit::compile(&std::fs::read_to_string(&args[1])?, 0)?;
    let bridge = MessageProofBridge::new(program.source)?;
    names.push("message_proof_entry_anchor".into());
    names.extend(bridge.transport_names().map(str::to_owned));
    let components: Vec<_> = bridge.source().components.iter().enumerate().map(|(id, c)| {
        let bit_widths: [usize; 3] = c.local_r1cs().map_or([0; 3], |l| {
            [&l.left, &l.right, &l.add].map(|r| r.iter()
                .rposition(|a| a.constant || !a.terms.is_empty()).map_or(0, |i| i + 1))
        });
        let bits = c.local_r1cs().map_or(0, |l| l.left.len());
        let terms: usize = c.local_r1cs().map_or(0, |l| l.left.iter().chain(&l.right)
            .chain(&l.add).map(|a| a.terms.len() + usize::from(a.constant)).sum());
        let (kind, native_widths) = match &c.relation {
            Relation::R1cs { .. } => ("boolean", [0; 3]),
            Relation::MixedR1cs { rows, .. } | Relation::FieldR1cs { rows } => {
                let widths = std::array::from_fn(|j| rows.iter().rposition(|r| {
                    r[j].constant != [0, 0] || r[j].terms.iter().any(|(_, v)| *v != [0, 0])
                }).map_or(0, |i| i + 1));
                ("native_or_mixed", widths)
            }
            Relation::Keccak => ("keccak", [0; 3]),
            Relation::Mul256 => ("mul256", [0; 3]),
        };
        json!({"id":id,"name":names[id],"kind":kind,"boolean_rows":bits,
            "boolean_terms":terms,"bit_channel_widths":bit_widths,
            "native_channel_widths":native_widths,"witness_words":c.witness_words,
            "send_slots":c.left.len(),"receive_slots":c.right.len(),
            "send_port_words":c.left.iter().map(Vec::len).sum::<usize>(),
            "receive_port_words":c.right.iter().map(Vec::len).sum::<usize>()})
    }).collect();
    std::fs::write(&args[2], serde_json::to_vec_pretty(&json!({"source_components":bridge.original_components(),
        "components":components}))?)?;
    Ok(())
}
