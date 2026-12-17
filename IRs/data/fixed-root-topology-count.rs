//! Read-only fixed-key graph closure counts; no evaluation, proof, or protocol change.
use rcs::{E, Verifier, programs::evm::{circuit, message_proof::MessageProofBridge, message_witness::{MessageClaim, MessageWitness}}, recursive_tensor::{Contents, Description, Node, NodeId}, verifier::Profile};
use serde_json::{Value, json};
use std::{collections::HashSet, path::PathBuf, time::Instant};

const KEY: &str = "Digest([64, 70, 39, 235, 30, 12, 163, 169, 210, 166, 45, 195, 253, 74, 23, 217, 21, 200, 190, 167, 78, 213, 232, 235, 181, 124, 221, 89, 138, 109, 145, 31])";

#[derive(Clone, Copy)]
enum Kind { Constant, Alias, Split, Sum }

fn kind(nodes: &[&Node], node: &Node) -> Kind {
    let Contents::Sum(patches) = &node.contents else { return Kind::Constant; };
    let factors = |p: &rcs::recursive_tensor::Patch| node.axis_bits.iter().zip(&nodes[p.tensor.index()].axis_bits).enumerate().filter_map(|(axis, (&high, &low))| (high != low).then_some((axis, low, high, p.offsets[axis]))).collect::<Vec<_>>();
    if let [zero, one] = patches.as_slice() {
        if zero.coefficient == [1, 0] && one.coefficient == [1, 0] {
            if let ([a], [b]) = (factors(zero).as_slice(), factors(one).as_slice()) {
                if a.0 == b.0 && a.1 == b.1 && a.2 == b.2 && a.2 == a.1 + 1 && a.3 == 0 && b.3 == 1 {
                    return if zero.tensor == one.tensor { Kind::Alias } else { Kind::Split };
                }
            }
        }
    }
    if let [edge] = patches.as_slice() {
        if edge.coefficient == [1, 0] && factors(edge).is_empty() { return Kind::Alias; }
    }
    Kind::Sum
}

fn closure(nodes: &[&Node], kinds: &[Kind], roots: &[NodeId]) -> Value {
    let Some(last) = roots.iter().map(|root| root.index()).max() else {
        return json!({"roots":0,"reachable_nodes":0,"constants":0,"aliases":0,"split_nodes":0,"sum_nodes":0,"sum_edges":0,"dependency_edges":0,"one_bit_factor_accesses":0,"long_factor_accesses":0,"unique_long_factors":0});
    };
    let mut reachable = vec![false; last + 1];
    for root in roots { reachable[root.index()] = true; }
    for id in (0..=last).rev() {
        if reachable[id] {
            if let Contents::Sum(patches) = &nodes[id].contents {
                for patch in patches { reachable[patch.tensor.index()] = true; }
            }
        }
    }
    let (mut constants, mut aliases, mut splits, mut sums, mut edges, mut onebit, mut long) = (0usize,0usize,0usize,0usize,0usize,0usize,0usize);
    let mut suffixes = HashSet::new();
    for (id, &selected) in reachable.iter().enumerate() {
        if !selected { continue; }
        match kinds[id] {
            Kind::Constant => constants += 1,
            Kind::Alias => aliases += 1,
            Kind::Split => splits += 1,
            Kind::Sum => {
                sums += 1;
                let Contents::Sum(patches) = &nodes[id].contents else { unreachable!() };
                edges += patches.len();
                for patch in patches {
                    for (axis, (&high, &low)) in nodes[id].axis_bits.iter().zip(&nodes[patch.tensor.index()].axis_bits).enumerate() {
                        if high == low + 1 { onebit += 1; }
                        else if high > low + 1 { long += 1; suffixes.insert((axis, low, high, patch.offsets[axis])); }
                    }
                }
            }
        }
    }
    json!({"roots":roots.len(),"last_node":last,"reachable_nodes":constants+aliases+splits+sums,"constants":constants,"aliases":aliases,"split_nodes":splits,"sum_nodes":sums,"sum_edges":edges,"dependency_edges":aliases+2*splits+edges,"one_bit_factor_accesses":onebit,"long_factor_accesses":long,"unique_long_factors":suffixes.len()})
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let args: Vec<_> = std::env::args().skip(1).collect();
    assert_eq!(args.len(), 4);
    let started = Instant::now();
    let (model, names) = circuit::compile(&std::fs::read_to_string(&args[0])?, 0)?;
    assert_eq!(names.len(), 985);
    let witness: MessageWitness = serde_json::from_slice(&std::fs::read(&args[1])?)?;
    let claim: MessageClaim = serde_json::from_slice(&std::fs::read(&args[2])?)?;
    assert_eq!(serde_json::to_value(&witness.claim)?, serde_json::to_value(&claim)?);
    assert_eq!(witness.frames.len(), 985);
    let counts: Vec<_> = witness.frames.iter().map(|frames| u32::try_from(frames.len()).unwrap()).collect();
    assert_eq!(counts.iter().sum::<u32>(), 445);
    let bridge = MessageProofBridge::new(model.source)?;
    let statement = bridge.statement(&claim, &counts)?;
    let key = Verifier::from_rcs(bridge.source(), Profile::default())?;
    assert_eq!(format!("{:?}", key.program_id()), KEY);
    assert_eq!(key.program().shape.components.len(), 998);
    assert_eq!(key.program().shape.output_bits, 13);
    let setup_ms = started.elapsed().as_secs_f64() * 1000.;
    let (dag, root): (&Description, NodeId) = key.tensor_description();
    let nodes: Vec<_> = dag.definitions().map(|(_, node)| node).collect();
    let kinds: Vec<_> = nodes.iter().map(|node| kind(&nodes, node)).collect();
    let Contents::Sum(patches) = &dag.definition(root)?.contents else { unreachable!() };
    let mut groups: [Vec<_>;3] = std::array::from_fn(|_| vec![]);
    for patch in patches {
        let [channel, _, _, _, component] = patch.offsets.as_slice() else { unreachable!() };
        groups[match channel { 0..=2 => 0, 3..=5 => 1, _ => 2 }].push((patch.tensor, *component));
    }
    let mut output = vec![];
    for (group, matrices) in groups.iter().enumerate() {
        let all: Vec<_> = matrices.iter().map(|&(root, _)| root).collect();
        let inactive: Vec<_> = matrices.iter().filter(|(_, c)| statement.counts[*c] == 0).map(|&(root, _)| root).collect();
        let active: Vec<_> = matrices.iter().filter(|(_, c)| statement.counts[*c] != 0).map(|&(root, _)| root).collect();
        output.push(json!({"group":group,"all":closure(&nodes,&kinds,&all),"inactive":closure(&nodes,&kinds,&inactive),"active":closure(&nodes,&kinds,&active)}));
    }
    let report = json!({"scope":"Read-only closure counts on the frozen current-main key. Fixture was validated separately; no new numeric evaluation, oracle or proof.","program_id":KEY,"components":statement.counts.len(),"active_components":statement.counts.iter().filter(|&&n| n != 0).count(),"nodes":nodes.len(),"patches":dag.patch_count(),"setup_ms":setup_ms,"groups":output});
    let out = PathBuf::from(&args[3]);
    std::fs::write(out, serde_json::to_vec_pretty(&report)?)?;
    println!("{}", serde_json::to_string_pretty(&report)?);
    let _ = E::ONE;
    Ok(())
}
