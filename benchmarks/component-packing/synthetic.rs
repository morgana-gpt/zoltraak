//! Shared word-aligned ADD/SHIFT relations for both Boolean packing profiles.
//!
//! Fixed-shift frames are `[initial, rhs, sum, shifted, ...]`. Variable-shift
//! frames are `[initial, rhs, sum, amount, mux_0, ..., mux_5, ...]`. Results feed
//! the next ADD. All sums are modulo 2^64. Shifts are explicitly constrained;
//! witness generation is never evidence that an operation is correct.
//!
//! Workers have no resource ports. A separate entry binds a public nonce, as in
//! the previous isolated arithmetic benchmark. This is not VM execution.
use rcs::{
    Component, Program, Statement,
    description::{AffineBit, Layer, Relation, WordSource},
};
use serde_json::{Value, json};
use std::collections::BTreeSet;

pub type Outcome<T> = Result<T, Box<dyn std::error::Error>>;
pub type Frames = Vec<Vec<Vec<u64>>>;
pub const NONCE: u64 = 0xfedc_ba98_7654_3210;
pub const DEFAULT_STAGES: usize = 4;
pub const WORKER_COMPONENTS: usize = 128;

#[derive(Clone, Debug)]
pub struct CaseSpec {
    pub name: &'static str,
    pub counts: Vec<u32>,
    pub stages: usize,
}

fn one_hot(count: u32) -> Vec<u32> {
    let mut counts = vec![0; WORKER_COMPONENTS];
    counts[0] = count;
    counts
}

/// Paired occupancy cases use exactly the same source/key and total visits.
pub fn case_specs() -> Vec<CaseSpec> {
    let mut cases = [1, 2, 8, 63, 64, 65]
        .map(|count| CaseSpec {
            name: match count {
                1 => "n1",
                2 => "n2",
                8 => "n8",
                63 => "n63",
                64 => "n64",
                65 => "n65",
                _ => unreachable!(),
            },
            counts: one_hot(count),
            stages: DEFAULT_STAGES,
        })
        .to_vec();
    for (hot, cold, count) in [
        ("hot128", "cold1", 1),
        ("hot384", "cold3", 3),
        ("hot1024", "cold8", 8),
    ] {
        cases.push(CaseSpec {
            name: hot,
            counts: one_hot(count * WORKER_COMPONENTS as u32),
            stages: DEFAULT_STAGES,
        });
        cases.push(CaseSpec {
            name: cold,
            counts: vec![count; WORKER_COMPONENTS],
            stages: DEFAULT_STAGES,
        });
    }
    let mut mixed = vec![0; WORKER_COMPONENTS];
    mixed[..28].copy_from_slice(&[1, 2, 8, 63, 64, 65, 53].repeat(4));
    cases.extend([
        CaseSpec {
            name: "mixed",
            counts: mixed,
            stages: DEFAULT_STAGES,
        },
        CaseSpec {
            name: "hot",
            counts: one_hot(65_536),
            stages: DEFAULT_STAGES,
        },
        CaseSpec {
            name: "ragged-rows",
            counts: vec![1, 2, 63, 64, 65],
            stages: 3,
        },
        CaseSpec {
            name: "variable-n65",
            counts: one_hot(65),
            stages: DEFAULT_STAGES,
        },
        CaseSpec {
            name: "variable-hot1024",
            counts: one_hot(1024),
            stages: DEFAULT_STAGES,
        },
        CaseSpec {
            name: "variable-cold8",
            counts: vec![8; WORKER_COMPONENTS],
            stages: DEFAULT_STAGES,
        },
        CaseSpec {
            name: "variable-hot",
            counts: one_hot(65_536),
            stages: DEFAULT_STAGES,
        },
    ]);
    cases
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct Shift {
    pub left: bool,
    pub amount: u32,
}

impl Shift {
    fn apply(self, value: u64) -> u64 {
        if self.left {
            value << self.amount
        } else {
            value >> self.amount
        }
    }
    fn source_bit(self, output: u32) -> Option<u32> {
        if self.left {
            output.checked_sub(self.amount)
        } else {
            (output + self.amount < 64).then_some(output + self.amount)
        }
    }
    fn label(self) -> String {
        format!("{}{}", if self.left { "shl" } else { "shr" }, self.amount)
    }
}

#[derive(Clone, Copy, Debug)]
pub enum Fault {
    Sum,
    Carry,
    Shift,
    ShiftBoundary,
    VisitBoundary,
    PublicNonce,
}

pub fn faults() -> [Fault; 6] {
    [
        Fault::Sum,
        Fault::Carry,
        Fault::Shift,
        Fault::ShiftBoundary,
        Fault::VisitBoundary,
        Fault::PublicNonce,
    ]
}

impl Fault {
    pub fn name(self) -> &'static str {
        match self {
            Self::Sum => "wrong-sum-low-bit",
            Self::Carry => "wrong-sum-interior-carry",
            Self::Shift => "wrong-copied-shift-bit",
            Self::ShiftBoundary => "wrong-zero-fill-shift-bit",
            Self::VisitBoundary => "wrong-sum-at-visit-64-or-last",
            Self::PublicNonce => "wrong-public-entry-nonce",
        }
    }
}

pub struct Fixture {
    pub source: Program,
    pub statement: Statement,
    pub metadata: Value,
    pub counts: Vec<u32>,
    pub stages: usize,
    pub shifts: Vec<Vec<Shift>>,
    pub variable: bool,
}

fn mix(mut value: u64) -> u64 {
    value = (value ^ (value >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
    value = (value ^ (value >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
    value ^ (value >> 31)
}

fn bit(word: usize, position: u32) -> AffineBit {
    AffineBit::wire(u32::try_from(word).unwrap() * 64 + position)
}

fn push_row(layer: &mut Layer, a: AffineBit, b: AffineBit, c: AffineBit) {
    layer.left.push(a);
    layer.right.push(b);
    layer.add.push(c);
}

// One carry_0=0 linear row and 63 carry recurrence rows; final carry discarded.
fn add_rows(layer: &mut Layer, a: usize, b: usize, sum: usize) {
    let carry = |i| bit(a, i).xor(bit(b, i)).xor(bit(sum, i));
    push_row(layer, AffineBit::default(), AffineBit::default(), carry(0));
    for i in 0..63 {
        let current = carry(i);
        push_row(
            layer,
            bit(a, i).xor(current.clone()),
            bit(b, i).xor(current.clone()),
            carry(i + 1).xor(current),
        );
    }
}

fn fixed_shift_rows(layer: &mut Layer, input: usize, output: usize, shift: Shift) {
    for i in 0..64u32 {
        let residual = shift
            .source_bit(i)
            .map_or_else(|| bit(output, i), |j| bit(output, i).xor(bit(input, j)));
        push_row(layer, AffineBit::default(), AffineBit::default(), residual);
    }
}

fn variable_shift_rows(
    layer: &mut Layer,
    input: usize,
    amount: usize,
    first_mux: usize,
    left: bool,
) {
    // Six explicit padding rows keep the amount bound in one 64-row block.
    for i in 0..64u32 {
        push_row(
            layer,
            AffineBit::default(),
            AffineBit::default(),
            if i < 6 {
                AffineBit::default()
            } else {
                bit(amount, i)
            },
        );
    }
    for stage in 0..6 {
        let previous = if stage == 0 {
            input
        } else {
            first_mux + stage - 1
        };
        let output = first_mux + stage;
        let shift = Shift {
            left,
            amount: 1 << stage,
        };
        for i in 0..64u32 {
            let delta = shift.source_bit(i).map_or_else(
                || bit(previous, i),
                |j| bit(previous, i).xor(bit(previous, j)),
            );
            // selector * (previous + shifted) + previous + output = 0.
            push_row(
                layer,
                bit(amount, stage as u32),
                delta,
                bit(previous, i).xor(bit(output, i)),
            );
        }
    }
}

fn component_shifts(component: usize, stages: usize) -> Vec<Shift> {
    (0..stages)
        .map(|stage| Shift {
            left: (component + stage) % 2 != 0,
            amount: 1
                + (mix((component as u64 + 1).wrapping_mul(0x9e37_79b9_7f4a_7c15) ^ stage as u64)
                    % 63) as u32,
        })
        .collect()
}

fn worker(shifts: &[Shift], variable: bool) -> Component {
    let stride = if variable { 9 } else { 3 };
    let mut layer = Layer::default();
    for (stage, &shift) in shifts.iter().enumerate() {
        let a = stride * stage;
        let rhs = a + 1;
        let sum = a + 2;
        assert_eq!(layer.left.len() % 64, 0);
        add_rows(&mut layer, a, rhs, sum);
        if variable {
            variable_shift_rows(&mut layer, sum, a + 3, a + 4, shift.left);
        } else {
            fixed_shift_rows(&mut layer, sum, a + 3, shift);
        }
    }
    assert_eq!(
        layer.left.len(),
        if variable { 512 } else { 128 } * shifts.len()
    );
    Component {
        subcircuits: vec![],
        witness_words: (1 + stride * shifts.len()) as u32,
        relation: Relation::R1cs { constraints: layer },
        left: vec![],
        right: vec![],
    }
}

impl Fixture {
    pub fn from_spec(spec: &CaseSpec) -> Outcome<Self> {
        Self::build(
            spec.name,
            spec.counts.clone(),
            spec.stages,
            spec.name.starts_with("variable-"),
        )
    }
    pub fn new(name: &str, counts: Vec<u32>, stages: usize) -> Outcome<Self> {
        Self::build(name, counts, stages, false)
    }
    pub fn new_variable(name: &str, counts: Vec<u32>, stages: usize) -> Outcome<Self> {
        Self::build(name, counts, stages, true)
    }
    fn build(name: &str, counts: Vec<u32>, stages: usize, variable: bool) -> Outcome<Self> {
        if counts.is_empty() || counts.iter().all(|&count| count == 0) {
            return Err("fixture needs at least one worker visit".into());
        }
        if stages == 0 || stages > 32 {
            return Err("fixture stages must be in 1..=32".into());
        }
        let shifts: Vec<_> = (0..counts.len())
            .map(|c| component_shifts(c, stages))
            .collect();
        let mut components: Vec<_> = shifts.iter().map(|s| worker(s, variable)).collect();
        let entry = u32::try_from(components.len())?;
        components.push(Component {
            subcircuits: vec![],
            witness_words: 1,
            relation: Relation::FieldR1cs {
                rows: vec![Default::default()],
            },
            left: vec![],
            right: vec![vec![
                WordSource::Constant(0),
                WordSource::Constant(u64::from(entry)),
                WordSource::Witness(0),
            ]],
        });
        let source = Program {
            version: rcs::PROTOCOL_VERSION,
            entry,
            components,
        };
        source.validate()?;
        let mut statement_counts = counts.clone();
        statement_counts.push(1);
        let statement = Statement {
            counts: statement_counts,
            public_input: vec![NONCE],
            initial_ram: vec![],
            final_ram: vec![],
            read_once: vec![],
            log_inv_rate: 1,
        };
        let metadata = fixture_metadata(name, &source, &counts, stages, &shifts, variable);
        Ok(Self {
            source,
            statement,
            metadata,
            counts,
            stages,
            shifts,
            variable,
        })
    }

    /// Run this before starting the primary-packing/prover timer.
    pub fn frames(&self, salt: usize) -> Frames {
        let mut frames = Vec::with_capacity(self.counts.len() + 1);
        for (component, (&count, shifts)) in self.counts.iter().zip(&self.shifts).enumerate() {
            let rows = (0..count)
                .map(|visit| {
                    let seed = (u64::from(visit) + 1).wrapping_mul(0x9e37_79b9_7f4a_7c15)
                        ^ (component as u64).wrapping_mul(0xd1b5_4a32_d192_ed03)
                        ^ (salt as u64).wrapping_mul(0xa24b_aed4_963e_e407);
                    let mut value = match visit % 8 {
                        0 => u64::MAX,
                        1 => 0,
                        2 => 0xaaaa_aaaa_aaaa_aaaa,
                        3 => (1 << 63) - 1,
                        _ => mix(seed),
                    };
                    let mut frame = vec![value];
                    for (stage, &shift) in shifts.iter().enumerate() {
                        let rhs = match (visit as usize + stage) % 8 {
                            0 | 3 => 1,
                            1 => u64::MAX,
                            2 => 0x5555_5555_5555_5555,
                            _ => mix(seed ^ (stage as u64 + 1).wrapping_mul(0xe703_7ed1_a0b4_28db)),
                        };
                        let sum = value.wrapping_add(rhs);
                        frame.extend([rhs, sum]);
                        if self.variable {
                            let amount = match (visit as usize + stage) % 8 {
                                0 => 63,
                                1 => 0,
                                2 => 1,
                                3 => 32,
                                _ => {
                                    mix(seed ^ (stage as u64).wrapping_mul(0x8ebc_6af0_9c88_c6e3))
                                        % 64
                                }
                            };
                            frame.push(amount);
                            value = sum;
                            for k in 0..6 {
                                if amount >> k & 1 != 0 {
                                    value = Shift {
                                        left: shift.left,
                                        amount: 1 << k,
                                    }
                                    .apply(value);
                                }
                                frame.push(value);
                            }
                        } else {
                            value = shift.apply(sum);
                            frame.push(value);
                        }
                    }
                    frame
                })
                .collect();
            frames.push(rows);
        }
        frames.push(vec![vec![NONCE]]);
        frames
    }

    /// Independent machine-integer semantics and concrete source constraints.
    pub fn validate_frames(&self, frames: &Frames) -> Outcome<()> {
        if frames.len() != self.counts.len() + 1 {
            return Err("wrong fixture component count".into());
        }
        let stride = if self.variable { 9 } else { 3 };
        for (component, (&count, shifts)) in self.counts.iter().zip(&self.shifts).enumerate() {
            if frames[component].len() != count as usize {
                return Err("wrong worker visit count".into());
            }
            for frame in &frames[component] {
                if frame.len() != 1 + stride * self.stages {
                    return Err("wrong worker frame width".into());
                }
                let mut value = frame[0];
                for (stage, &shift) in shifts.iter().enumerate() {
                    let first = stride * stage;
                    let sum = frame[first + 2];
                    if sum != value.wrapping_add(frame[first + 1]) {
                        return Err("wrong ADD semantics".into());
                    }
                    if self.variable {
                        let amount = frame[first + 3];
                        if amount >= 64 {
                            return Err("unbounded variable shift".into());
                        }
                        value = sum;
                        for k in 0..6 {
                            if amount >> k & 1 != 0 {
                                value = Shift {
                                    left: shift.left,
                                    amount: 1 << k,
                                }
                                .apply(value);
                            }
                            if value != frame[first + 4 + k] {
                                return Err("wrong barrel-shift intermediate".into());
                            }
                        }
                        if value
                            != (Shift {
                                left: shift.left,
                                amount: amount as u32,
                            })
                            .apply(sum)
                        {
                            return Err("wrong variable shift semantics".into());
                        }
                    } else {
                        value = shift.apply(sum);
                        if value != frame[first + 3] {
                            return Err("wrong fixed shift semantics".into());
                        }
                    }
                }
            }
        }
        if frames.last().unwrap() != &vec![vec![NONCE]] {
            return Err("wrong public entry nonce".into());
        }
        rcs::programs::evm::validate::local_frames(&self.source, frames)?;
        Ok(())
    }

    pub fn invalid_frames(&self, frames: &Frames, fault: Fault) -> Frames {
        let mut invalid = frames.clone();
        if matches!(fault, Fault::PublicNonce) {
            invalid.last_mut().unwrap()[0][0] ^= 1;
            return invalid;
        }
        let component = if matches!(fault, Fault::VisitBoundary) {
            self.counts
                .iter()
                .position(|&count| count >= 65)
                .unwrap_or_else(|| {
                    self.counts
                        .iter()
                        .enumerate()
                        .max_by_key(|(_, count)| *count)
                        .unwrap()
                        .0
                })
        } else {
            self.counts.iter().position(|&count| count != 0).unwrap()
        };
        let shift = self.shifts[component][0];
        let output = if self.variable { 9 } else { 3 };
        let amount = if self.variable {
            frames[component][0][3] as u32
        } else {
            shift.amount
        };
        let copied = if shift.left { amount } else { 0 };
        let boundary = if shift.left { 0 } else { 63 };
        let (visit, word, bit) = match fault {
            Fault::Sum => (0, 2, 0),
            Fault::Carry => (0, 2, 32),
            Fault::Shift => (0, output, copied),
            Fault::ShiftBoundary => (0, output, boundary),
            Fault::VisitBoundary => ((self.counts[component] as usize - 1).min(64), 2, 63),
            Fault::PublicNonce => unreachable!(),
        };
        invalid[component][visit][word] ^= 1u64 << bit;
        invalid
    }
}

pub fn fixture(name: &str) -> Outcome<Fixture> {
    let spec = case_specs()
        .into_iter()
        .find(|case| case.name == name)
        .ok_or("unknown synthetic case")?;
    Fixture::from_spec(&spec)
}

/// Stable shape-delimited FNV-1a. Reproducibility checksum, not a commitment.
pub fn checksum(frames: &Frames) -> String {
    let mut hash = 0xcbf2_9ce4_8422_2325u64;
    let mut absorb = |word: u64| {
        for byte in word.to_le_bytes() {
            hash = (hash ^ u64::from(byte)).wrapping_mul(0x0000_0100_0000_01b3);
        }
    };
    absorb(frames.len() as u64);
    for component in frames {
        absorb(component.len() as u64);
        for frame in component {
            absorb(frame.len() as u64);
            for &word in frame {
                absorb(word);
            }
        }
    }
    format!("{hash:016x}")
}

fn fixture_metadata(
    name: &str,
    source: &Program,
    counts: &[u32],
    stages: usize,
    shifts: &[Vec<Shift>],
    variable: bool,
) -> Value {
    let visits: u64 = counts.iter().copied().map(u64::from).sum();
    let rows_per_stage = if variable { 512u64 } else { 128 };
    let rows = rows_per_stage * stages as u64;
    let primary_words_per_visit = 1 + if variable { 9 } else { 3 } * stages;
    let old_packed_rows: u64 = counts
        .iter()
        .map(|&count| rows * u64::from(count.div_ceil(64)))
        .sum();
    let new_packed_rows = rows.div_ceil(64) * visits;
    let distinct_shapes = if variable {
        shifts
            .iter()
            .map(|s| s.iter().map(|s| s.left).collect::<Vec<_>>())
            .collect::<BTreeSet<_>>()
            .len()
    } else {
        shifts.iter().cloned().collect::<BTreeSet<_>>().len()
    };
    let (mut terms, mut nonlinear_rows, mut linear_rows, mut zero_rows) = (0u64, 0u64, 0u64, 0u64);
    let (mut nonlinear_blocks, mut residual_blocks) = (0u64, 0u64);
    for component in &source.components[..source.entry as usize] {
        let layer = component.local_r1cs().unwrap();
        for ((a, b), c) in layer.left.iter().zip(&layer.right).zip(&layer.add) {
            terms += (a.terms.len() + b.terms.len() + c.terms.len()) as u64;
            if !a.terms.is_empty() && !b.terms.is_empty() {
                nonlinear_rows += 1;
            } else if !c.terms.is_empty() || c.constant {
                linear_rows += 1;
            } else {
                zero_rows += 1;
            }
        }
        for first in (0..layer.left.len()).step_by(64) {
            let end = (first + 64).min(layer.left.len());
            if (first..end)
                .any(|i| !layer.left[i].terms.is_empty() && !layer.right[i].terms.is_empty())
            {
                nonlinear_blocks += 1;
            }
            if (first..end).any(|i| !layer.add[i].terms.is_empty() || layer.add[i].constant) {
                residual_blocks += 1;
            }
        }
    }
    json!({
        "name": name,
        "relation": if variable { "chained modulo-2^64 ADD and checked variable logical barrel shift" } else { "chained modulo-2^64 ADD and checked fixed logical SHL/SHR" },
        "source_builder": "explicit public Boolean R1cs; witness recipe is outside the proof",
        "frame_layout": if variable { "[initial, rhs, sum, amount, mux_0, ..., mux_5, ...]" } else { "[initial, rhs, sum, shifted, ...]" },
        "variable_shift": variable,
        "worker_components": counts.len(), "distinct_worker_shapes": distinct_shapes,
        "worker_counts": counts, "worker_visits": visits, "stages_per_visit": stages,
        "adds": visits * stages as u64, "shifts": visits * stages as u64,
        "worker_primary_words_per_visit": primary_words_per_visit,
        "source_primary_words": visits * primary_words_per_visit as u64 + 1,
        "entry_primary_words": 1, "boolean_rows_per_worker": rows,
        "boolean_rows_per_add": 64, "boolean_rows_per_shift": rows_per_stage - 64,
        "nonlinear_rows_per_stage": if variable { 447 } else { 63 },
        "linear_rows_per_stage": if variable { 59 } else { 65 },
        "dummy_row_padding_per_stage": if variable { 6 } else { 0 },
        "dummy_row_padding_fraction": if variable { 6.0 / 512.0 } else { 0.0 },
        "row_alignment": 64, "row_power_of_two_padding": rows.next_power_of_two() - rows,
        "source_matrix_nonzero_terms": terms,
        "source_nonlinear_rows": nonlinear_rows, "source_linear_rows": linear_rows,
        "source_zero_rows": zero_rows,
        "source_nonlinear_row_blocks": nonlinear_blocks,
        "source_residual_row_blocks": residual_blocks,
        "theoretical_old_rs64_packed_rows": old_packed_rows,
        "theoretical_component_rs64_packed_rows": new_packed_rows,
        "theoretical_old_lane_occupancy": (rows * visits) as f64 / (64 * old_packed_rows) as f64,
        "theoretical_component_lane_occupancy": 1.0,
        "shift_patterns": shifts.iter().map(|s| s.iter().map(|s| s.label()).collect::<Vec<_>>()).collect::<Vec<_>>(),
        "receipt": "one public entry nonce; all worker inputs and results are private",
        "scope": "isolated synthetic relation with complete commitment/permutation/WHIR proof, not a VM benchmark",
    })
}
