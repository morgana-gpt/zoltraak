//! Witness coordinator for the owned aligned128 ECRECOVER success fragment.
//! Local validation binds RAM/control/receipt bytes; secp recovery is a separate
//! mandatory outer check of the typed public receipt, not a host advice oracle.
use super::{integers, native_receipt::{NativeReceiptV1, ECRECOVER_GAS}, validate};
use crate::{dsl::Program, Error, ErrorPath, ErrorType, Result};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

pub const SUCCESS_COMPONENT: &str = "native_ecrecover_success_aligned128_v1";

#[derive(Clone, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct EcrecoverSuccessJob {
    pub run: u64,
    pub child: u64,
    pub start_clock: u64,
    pub gas_in: u64,
    pub source_owner: u64,
    pub source_offset: u64,
    pub descriptor_previous_clock: u64,
    pub output_previous_clock: u64,
    pub input_words: [u64;16],
    pub input_previous_clocks: [u64;4],
    pub output_words: [u64;4],
}

#[derive(Serialize)]
pub struct EcrecoverSuccessReport {
    pub receipt: NativeReceiptV1,
    pub initial_boundary: Vec<Vec<u64>>,
    pub final_boundary: Vec<Vec<u64>>,
    pub component_visits: BTreeMap<String,usize>,
    pub pending_native_checks: usize,
}

pub struct EcrecoverSuccessExecution {
    pub frames: Vec<Vec<Vec<u64>>>,
    pub report: EcrecoverSuccessReport,
}

fn invalid(reason: impl Into<String>) -> Error {
    Error::new(ErrorPath::Witness,ErrorType::ProofRejected,reason.into())
}
fn memory(space:u64,owner:u64,index:u64,time:u64,value:&[u64]) -> Vec<u64> {
    let mut row=vec![1,space,owner,index,time]; row.extend_from_slice(value); row
}

pub fn execute(program:&Program,names:&[String],job:EcrecoverSuccessJob) -> Result<EcrecoverSuccessExecution> {
    if job.source_offset%32!=0 || job.source_offset.checked_add(128).is_none_or(|n|n >= 1<<26) {
        return Err(invalid("ECRECOVER fragment requires aligned affordable 128-byte RAM view"));
    }
    let end_clock=job.start_clock.checked_add(1).ok_or_else(||invalid("ECRECOVER clock overflow"))?;
    let gas_out=job.gas_in.checked_sub(ECRECOVER_GAS).ok_or_else(||invalid("ECRECOVER gas below 3000"))?;
    let receipt=NativeReceiptV1 {run:job.run,child:job.child,start_clock:job.start_clock,end_clock,
        gas_in:job.gas_in,gas_out,input_words:job.input_words,output_words:job.output_words};
    receipt.check_shape()?;
    let id=names.iter().position(|name|name==SUCCESS_COMPONENT).ok_or_else(||invalid("ECRECOVER source worker missing"))?;
    let mut arguments=vec![job.run,job.child,job.start_clock,job.gas_in,job.source_owner,job.source_offset,
        job.descriptor_previous_clock,job.output_previous_clock];
    arguments.extend(job.input_words);arguments.extend(job.input_previous_clocks);arguments.extend(job.output_words);
    let execution=program.run(id as u32,&arguments,|_,site,context,count|integers::witness_advice(site,context,count))?;
    validate::local_frames(&program.source,&execution.frames)?;
    let descriptor=[job.source_owner,job.source_offset,128,0];
    let mut initial=vec![vec![30,job.run,job.child,job.start_clock,1,0,0,job.gas_in,0,0,0],
        memory(4,job.child,0x100,job.descriptor_previous_clock,&descriptor),
        memory(0,job.child,0,job.output_previous_clock,&[0;4])];
    let mut final_=vec![memory(4,job.child,0x100,job.start_clock,&descriptor),
        memory(0,job.child,0,job.start_clock,&job.output_words),receipt.to_tuple(),
        vec![16,job.run,job.child,end_clock,0,gas_out,job.child,0,32]];
    for index in 0..4 {
        let value=&job.input_words[index*4..index*4+4];
        initial.push(memory(0,job.source_owner,job.source_offset/32+index as u64,job.input_previous_clocks[index],value));
        final_.push(memory(0,job.source_owner,job.source_offset/32+index as u64,job.start_clock,value));
    }
    let messages=validate::word_messages(&program.source,&execution.frames)?;
    let mut balance=BTreeMap::<Vec<u64>,i64>::new();
    for (rows,delta) in [(messages.sends,1),(messages.receives,-1),(initial.clone(),1),(final_.clone(),-1)] {
        for mut row in rows { row.resize(64,0); *balance.entry(row).or_default()+=delta; }
    }
    if balance.values().any(|&v|v!=0) { return Err(invalid("ECRECOVER owned fragment boundary mismatch")); }
    let visits=names.iter().zip(&execution.frames).filter(|(_,frames)|!frames.is_empty())
        .map(|(name,frames)|(name.clone(),frames.len())).collect();
    Ok(EcrecoverSuccessExecution {frames:execution.frames,report:EcrecoverSuccessReport {receipt,
        initial_boundary:initial,final_boundary:final_,component_visits:visits,pending_native_checks:1}})
}
