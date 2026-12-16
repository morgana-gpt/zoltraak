//! Close auxiliary state and readonly histories against an authoritative
//! literal admitted-message context. Message89 remains for real root entry.
use super::{admitted_message, validate};
use crate::dsl::Program;
use crate::{Error, ErrorPath, Result};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};

type OrderedKey = [u64; 7];
fn invalid(reason: &'static str) -> Error {
    Error::must_not_happen(ErrorPath::Witness, reason)
}
fn ordered_key(owner: [u64; 3], key: [u64; 4]) -> OrderedKey {
    [owner[2], owner[1], owner[0], key[3], key[2], key[1], key[0]]
}
fn state_record(
    namespace: u64,
    generation: u64,
    owner: [u64; 3],
    key: [u64; 4],
    timestamp: u64,
    value: [u64; 4],
) -> Vec<u64> {
    let mut tuple = vec![1, namespace];
    tuple.extend(owner);
    tuple.push(generation);
    tuple.extend(key);
    tuple.push(timestamp);
    tuple.extend(value);
    tuple
}
fn memory_record(
    namespace: u64,
    owner: u64,
    index: u64,
    timestamp: u64,
    value: &[u64],
) -> Vec<u64> {
    let mut tuple = vec![1, namespace, owner, index, timestamp];
    tuple.extend(value);
    tuple
}

#[derive(Clone, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct StateClosingEndpoint {
    pub namespace: u64,
    pub owner: [u64; 3],
    pub key: [u64; 4],
    pub timestamp: u64,
    pub value: [u64; 4],
}
#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct InputClosingTimestamp {
    pub index: u64,
    pub timestamp: u64,
}
#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct HistoryClosingTimestamp {
    pub namespace: u64,
    pub index: [u64; 4],
    pub timestamp: u64,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RootAuxiliaryJob {
    pub admission: admitted_message::AdmittedMessage,
    #[serde(default)]
    pub state: Vec<StateClosingEndpoint>,
    #[serde(default)]
    pub input_timestamps: Vec<InputClosingTimestamp>,
    #[serde(default)]
    pub history_timestamps: Vec<HistoryClosingTimestamp>,
    #[serde(default)]
    pub environment_timestamps: [u64; 11],
}
#[derive(Serialize)]
pub struct RootAuxiliaryReport {
    pub public: admitted_message::NormalizedMessage,
    pub histories_before: Vec<Vec<u64>>,
    pub histories_after: Vec<Vec<u64>>,
    pub component_visits: BTreeMap<String, usize>,
}
impl RootAuxiliaryReport {
    /// Declaration direction: final execution histories are incoming, and
    /// their authenticated initial histories are outgoing.89 is not consumed.
    pub fn initial_boundary(&self) -> Vec<Vec<u64>> {
        std::iter::once(self.public.environment.clone())
            .chain(self.public.auxiliary.iter().cloned())
            .chain(self.histories_after.iter().cloned())
            .collect()
    }
    pub fn final_boundary(&self) -> Vec<Vec<u64>> {
        self.histories_before.clone()
    }
}
pub struct RootAuxiliaryExecution {
    pub frames: Vec<Vec<Vec<u64>>>,
    pub report: RootAuxiliaryReport,
}
impl RootAuxiliaryExecution {
    pub fn validate(&self, program: &Program) -> Result<()> {
        validate::local_frames(&program.source, &self.frames)?;
        let messages = validate::word_messages(&program.source, &self.frames)?;
        let mut counts = BTreeMap::<Vec<u64>, i64>::new();
        for (rows, delta) in [
            (messages.sends, 1),
            (messages.receives, -1),
            (self.report.initial_boundary(), 1),
            (self.report.final_boundary(), -1),
        ] {
            for mut tuple in rows {
                if tuple.len() > 64 {
                    return Err(invalid("auxiliary boundary exceeds the64-word bus"));
                }
                tuple.resize(64, 0);
                *counts.entry(tuple).or_default() += delta;
            }
        }
        if counts.values().any(|&count| count != 0) {
            return Err(invalid(
                "auxiliary public facts/history boundary does not close",
            ));
        }
        Ok(())
    }
    pub fn report_json(&self) -> Result<String> {
        Ok(serde_json::to_string(&self.report)?)
    }
}

struct Builder<'a> {
    program: &'a Program,
    names: &'a [String],
    frames: Vec<Vec<Vec<u64>>>,
    before: Vec<Vec<u64>>,
    after: Vec<Vec<u64>>,
}
impl Builder<'_> {
    fn invoke(&mut self, name: &str, arguments: &[u64]) -> Result<()> {
        let id = self
            .names
            .iter()
            .position(|candidate| candidate == name)
            .ok_or_else(|| invalid("missing root auxiliary component"))?;
        let produced = self.program.run(id as u32, arguments, |_, _, _, _| {
            Err(invalid("unexpected root auxiliary advice"))
        })?;
        for (saved, visits) in self.frames.iter_mut().zip(produced.frames) {
            saved.extend(visits);
        }
        Ok(())
    }
    fn history(&mut self, before: Vec<u64>, after: Vec<u64>) {
        self.before.push(before);
        self.after.push(after);
    }
}

pub fn execute(
    program: &Program,
    names: &[String],
    job: RootAuxiliaryJob,
) -> Result<RootAuxiliaryExecution> {
    let public = admitted_message::normalize(&job.admission)?;
    let run = job.admission.run;
    let generation = job.admission.generation;
    let mut builder = Builder {
        program,
        names,
        frames: vec![vec![]; names.len()],
        before: vec![],
        after: vec![],
    };
    let mut endpoints = BTreeMap::<(u64, OrderedKey), StateClosingEndpoint>::new();
    for endpoint in job.state {
        if !(12..=14).contains(&endpoint.namespace)
            || endpoint.owner[2] > u64::from(u32::MAX)
            || (endpoint.namespace == 14 && endpoint.key != [0; 4])
            || (endpoint.namespace != 12
                && (endpoint.value[0] > 1 || endpoint.value[1..] != [0; 3]))
        {
            return Err(invalid("auxiliary state namespace/address/key/bit profile"));
        }
        if endpoints
            .insert(
                (
                    endpoint.namespace,
                    ordered_key(endpoint.owner, endpoint.key),
                ),
                endpoint,
            )
            .is_some()
        {
            return Err(invalid("duplicate auxiliary state key"));
        }
    }
    let mut public_warm = BTreeSet::new();
    for packet in public.auxiliary.iter().filter(|packet| packet[1] == 1) {
        let namespace = packet[2];
        let owner: [u64; 3] = packet[5..8].try_into().unwrap();
        let key: [u64; 4] = packet[8..12].try_into().unwrap();
        let ordered = (namespace, ordered_key(owner, key));
        public_warm.insert(ordered);
        let endpoint = endpoints.entry(ordered).or_insert(StateClosingEndpoint {
            namespace,
            owner,
            key,
            timestamp: 0,
            value: [1, 0, 0, 0],
        });
        if endpoint.value != [1, 0, 0, 0] {
            return Err(invalid("public initially warm key has nonwarm final value"));
        }
    }
    for namespace in [12, 13, 14] {
        let account = namespace == 14;
        let mut cursor = vec![run, generation, 0, 0, 0, 0];
        if !account {
            cursor.extend([0; 4]);
        }
        for (&(endpoint_namespace, ordered), endpoint) in &endpoints {
            if endpoint_namespace != namespace {
                continue;
            }
            let initially_warm = public_warm.contains(&(namespace, ordered));
            let mut arguments = cursor.clone();
            arguments.extend(endpoint.owner);
            if !account {
                arguments.extend(endpoint.key);
            }
            arguments.push(endpoint.timestamp);
            let name = match (namespace, initially_warm) {
                (12, _) => {
                    arguments.extend(endpoint.value);
                    "root_transient_declare"
                }
                (13, false) => {
                    arguments.push(endpoint.value[0]);
                    "root_slot_warmth_cold"
                }
                (13, true) => "root_slot_warmth_public",
                (14, false) => {
                    arguments.push(endpoint.value[0]);
                    "root_account_warmth_cold"
                }
                (14, true) => "root_account_warmth_public",
                _ => unreachable!(),
            };
            builder.invoke(name, &arguments)?;
            builder.history(
                state_record(
                    namespace,
                    generation,
                    endpoint.owner,
                    endpoint.key,
                    0,
                    [u64::from(initially_warm), 0, 0, 0],
                ),
                state_record(
                    namespace,
                    generation,
                    endpoint.owner,
                    endpoint.key,
                    endpoint.timestamp,
                    endpoint.value,
                ),
            );
            cursor = vec![run, generation, 1];
            cursor.extend(endpoint.owner);
            if !account {
                cursor.extend(endpoint.key);
            }
        }
        builder.invoke(
            match namespace {
                12 => "root_transient_anchor",
                13 => "root_slot_warmth_anchor",
                14 => "root_account_warmth_anchor",
                _ => unreachable!(),
            },
            &cursor,
        )?;
    }

    let mut input_timestamps = BTreeMap::new();
    for endpoint in job.input_timestamps {
        if input_timestamps
            .insert(endpoint.index, endpoint.timestamp)
            .is_some()
        {
            return Err(invalid("duplicate auxiliary input closing timestamp"));
        }
    }
    let mut history_timestamps = BTreeMap::new();
    for endpoint in job.history_timestamps {
        if history_timestamps
            .insert((endpoint.namespace, endpoint.index), endpoint.timestamp)
            .is_some()
        {
            return Err(invalid("duplicate auxiliary history closing timestamp"));
        }
    }
    for packet in &public.auxiliary {
        match packet[1] {
            2 => {
                let timestamp = input_timestamps.remove(&packet[4]).unwrap_or(0);
                let mut arguments = packet[2..].to_vec();
                arguments.push(timestamp);
                builder.invoke("root_input_declare", &arguments)?;
                builder.history(
                    memory_record(2, packet[3], packet[4], 0, &packet[5..9]),
                    memory_record(2, packet[3], packet[4], timestamp, &packet[5..9]),
                );
            }
            3 => {
                let namespace = packet[2];
                let index: [u64; 4] = packet[4..8].try_into().unwrap();
                let value: [u64; 4] = packet[8..12].try_into().unwrap();
                let timestamp = history_timestamps.remove(&(namespace, index)).unwrap_or(0);
                let mut arguments = packet[3..].to_vec();
                arguments.push(timestamp);
                builder.invoke(
                    if namespace == 18 {
                        "root_block_history_declare"
                    } else {
                        "root_blob_history_declare"
                    },
                    &arguments,
                )?;
                builder.history(
                    state_record(namespace, run, [0; 3], index, 0, value),
                    state_record(namespace, run, [0; 3], index, timestamp, value),
                );
            }
            _ => {}
        }
    }
    if !input_timestamps.is_empty() || !history_timestamps.is_empty() {
        return Err(invalid(
            "closing timestamp names an unauthorized input/history index",
        ));
    }
    let mut environment_arguments = public.environment[1..].to_vec();
    environment_arguments.extend(job.environment_timestamps);
    builder.invoke("root_environment_declare", &environment_arguments)?;
    let keys = [
        0x32, 0x3a, 0x41, 0x42, 0x43, 0x44, 0x45, 0x46, 0x48, 0x4a, 0x49,
    ];
    for (index, key) in keys.into_iter().enumerate() {
        let value = &public.environment[2 + 4 * index..6 + 4 * index];
        builder.history(
            memory_record(6, run, key, 0, value),
            memory_record(6, run, key, job.environment_timestamps[index], value),
        );
    }
    let component_visits = names
        .iter()
        .zip(&builder.frames)
        .filter(|(_, visits)| !visits.is_empty())
        .map(|(name, visits)| (name.clone(), visits.len()))
        .collect();
    let executed = RootAuxiliaryExecution {
        frames: builder.frames,
        report: RootAuxiliaryReport {
            public,
            histories_before: builder.before,
            histories_after: builder.after,
            component_visits,
        },
    };
    executed.validate(program)?;
    Ok(executed)
}

pub fn execute_json(
    program: &Program,
    names: &[String],
    json: &str,
) -> Result<RootAuxiliaryExecution> {
    execute(program, names, serde_json::from_str(json)?)
}
