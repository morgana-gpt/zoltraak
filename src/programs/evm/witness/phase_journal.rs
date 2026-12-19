//! Existing joint declarations for the three journal RAM cells. Final endpoints
//! are promises until composed with every actual journal write.
use crate::dsl::Program;
use crate::programs::evm::validate;
use crate::{Error, ErrorPath, ErrorType, Result};
use serde_json::{Value, json};
use std::collections::BTreeMap;

type Frames = Vec<Vec<Vec<u64>>>;
fn require(condition: bool, reason: &'static str) -> Result<()> {
    if condition {
        Ok(())
    } else {
        Err(Error::new(
            ErrorPath::Witness,
            ErrorType::ProofRejected,
            reason,
        ))
    }
}

pub struct JournalDeclarations {
    pub steps: Vec<Value>,
    pub frames: Frames,
    pub initial_memory: Vec<Vec<u64>>,
    pub final_memory: Vec<Vec<u64>>,
}

/// Consume the actual demand24 and final histories; emit one initial zero
/// history per declared cell. Retain this recipe once, replacing its endpoints
/// when needed. Never overwrite current histories with initial rows.
pub fn execute(
    program: &Program,
    names: &[String],
    demand: &[u64],
    endpoints: &[Vec<u64>],
) -> Result<JournalDeclarations> {
    require(
        demand.len() == 4 && demand[0] == 24,
        "journal declaration demand schema",
    )?;
    let mut grouped = BTreeMap::<u64, BTreeMap<u64, Vec<u64>>>::new();
    for row in endpoints {
        require(
            row.len() == 9
                && row[0] == 1
                && (8..=10).contains(&row[1])
                && row[2] == demand[1]
                && row[3] < demand[2]
                && row[4] <= demand[3],
            "journal endpoint outside owned declaration demand",
        )?;
        require(
            grouped
                .entry(row[3])
                .or_default()
                .insert(row[1], row.clone())
                .is_none(),
            "duplicate journal namespace/index endpoint",
        )?;
    }
    let mut initial_memory = vec![];
    let mut final_memory = vec![];
    let mut rows = vec![];
    for (index, cells) in grouped {
        require(
            cells.len() == 3,
            "journal index must have all three cell namespaces",
        )?;
        let stamp = cells[&8][4];
        require(
            (8..=10).all(|namespace| cells[&namespace][4] == stamp),
            "journal triple timestamps disagree",
        )?;
        let mut inputs = vec![index, stamp];
        for namespace in 8..=10 {
            let cell = &cells[&namespace];
            inputs.extend(&cell[5..9]);
            let mut initial = vec![1, namespace, demand[1], index, 0];
            initial.extend([0; 4]);
            initial_memory.push(initial);
            final_memory.push(cell.clone());
        }
        rows.push(inputs);
    }
    let mut frames = vec![vec![]; names.len()];
    let mut steps = vec![];
    let mut cursor = 0;
    let mut invoke = |component: String, inputs: Vec<u64>| -> Result<()> {
        let id = names.iter().position(|name| *name == component);
        require(
            id.is_some(),
            "missing original journal declaration component",
        )?;
        let execution = program.run(id.unwrap() as u32, &inputs, |_, _, _, _| {
            Err(Error::new(
                ErrorPath::Witness,
                ErrorType::ProofRejected,
                "unexpected journal declaration advice",
            ))
        })?;
        validate::local_frames(&program.source, &execution.frames)?;
        require(
            frames.len() == execution.frames.len(),
            "journal declaration component directory",
        )?;
        for (saved, produced) in frames.iter_mut().zip(execution.frames) {
            saved.extend(produced);
        }
        steps.push(json!({"replacement_key":null,"operation":{"kind":"kernel","component":component,"inputs":inputs}}));
        Ok(())
    };
    for chunk in rows.chunks(8) {
        let mut inputs = vec![demand[1], cursor, demand[2], demand[3]];
        for row in chunk {
            inputs.extend(row);
        }
        invoke(format!("declare_journal_{}", chunk.len()), inputs)?;
        cursor = chunk.last().unwrap()[0].checked_add(1).ok_or_else(|| {
            Error::new(
                ErrorPath::Witness,
                ErrorType::ProofRejected,
                "journal cursor overflow",
            )
        })?;
    }
    invoke(
        "declare_journal_anchor".to_owned(),
        vec![demand[1], cursor, demand[2], demand[3]],
    )?;
    let messages = validate::word_messages(&program.source, &frames)?;
    let width = program
        .source
        .components
        .iter()
        .flat_map(|component| component.left.iter().chain(&component.right))
        .map(Vec::len)
        .max()
        .unwrap_or(0);
    require(width >= 9, "journal declaration bus width")?;
    let mut balance = BTreeMap::<Vec<u64>, i64>::new();
    for (tuples, sign) in [
        (messages.sends, 1),
        (messages.receives, -1),
        (
            std::iter::once(demand.to_vec())
                .chain(final_memory.iter().cloned())
                .collect(),
            1,
        ),
        (initial_memory.clone(), -1),
    ] {
        for mut row in tuples {
            require(
                row.len() <= width,
                "journal declaration tuple exceeds bus width",
            )?;
            row.resize(width, 0);
            *balance.entry(row).or_default() += sign;
        }
    }
    require(
        balance.values().all(|&count| count == 0),
        "journal declaration boundary does not close",
    )?;
    Ok(JournalDeclarations {
        steps,
        frames,
        initial_memory,
        final_memory,
    })
}
