//! Lower ordinary RCS calls and component rows into the fixed program tensor.
use super::*;
use crate::description::Relation;
use shape::log;
impl Program {
    /// The dedicated Keccak relation uses the ordinary 50-word call ABI.
    /// Boolean rows, field rows and ports share the same bit columns.
    pub fn from_rcs(rcs: &crate::Program, profile: Profile) -> Result<Self> {
        rcs.validate()?;
        let tuple_words = rcs
            .components
            .iter()
            .flat_map(|c| c.left.iter().chain(&c.right))
            .map(Vec::len)
            .max()
            .unwrap_or(1);
        let word_bits = log(tuple_words as u64);
        let mut components = Vec::new();
        let mut tensor = Vec::new();
        let mut max_input = 0;
        let mut max_output = 1usize << rs64::LOW;
        for (id, c) in rcs.components.iter().enumerate() {
            let slots = [c.left.len() as u32, c.right.len() as u32];
            let keccak = c.is_keccak();
            let mul256 = matches!(c.relation, Relation::Mul256);
            components.push(Component {
                slots,
                keccak,
                mul256,
            });
            max_output = max_output.max((slots[0].max(slots[1]) as usize) << word_bits);
            if mul256 {
                max_input = max_input.max(1024);
                continue;
            }
            if keccak {
                max_input = max_input.max(keccak::OUTPUT + keccak::BITS);
                continue;
            }
            max_input = max_input.max(c.witness_words as usize * 64);
            let mut emit = |channel, row: usize, column, coefficient| {
                if coefficient != [0; 2] {
                    tensor.push(Entry {
                        channel,
                        row: row as u32,
                        column,
                        component: id as u32,
                        coefficient,
                    });
                }
            };
            if let Some(layer) = c.local_r1cs() {
                max_output = max_output.max(layer.left.len());
                for (ch, rows) in [
                    (Channel::BitA, &layer.left),
                    (Channel::BitB, &layer.right),
                    (Channel::BitC, &layer.add),
                ] {
                    for (j, r) in rows.iter().enumerate() {
                        if r.constant {
                            emit(ch, j, None, [1, 0]);
                        }
                        for &i in &r.terms {
                            emit(ch, j, Some(i), [1, 0]);
                        }
                    }
                }
            }
            if let Relation::FieldR1cs { rows } = &c.relation {
                max_output = max_output.max(rows.len());
                for (j, row) in rows.iter().enumerate() {
                    for (ch, r) in [Channel::A, Channel::B, Channel::C].into_iter().zip(row) {
                        emit(ch, j, None, r.constant);
                        // Field rows in source descriptions name 64-bit limbs.
                        // Expand each limb over the same bits as the tuple map.
                        for &(i, [lo, hi]) in &r.terms {
                            for bit in 0..64 {
                                let w = E::new(lo, hi) * E::new(1 << bit, 0);
                                emit(ch, j, Some(64 * i + bit), [w.c0, w.c1]);
                            }
                        }
                    }
                }
            }
            for (ch, side) in [(Channel::Left, &c.left), (Channel::Right, &c.right)] {
                for (j, tuple) in side.iter().enumerate() {
                    for (i, source) in tuple.iter().enumerate() {
                        let row = (j << word_bits) + i;
                        let mut affine = 0;
                        for b in 0..64 {
                            let bit = source.bit(b);
                            affine ^= u64::from(bit.constant) << b;
                            for col in bit.terms {
                                emit(ch, row, Some(col), [1 << b, 0]);
                            }
                        }
                        emit(ch, row, None, [affine, 0]);
                    }
                }
            }
        }
        let p = Self {
            profile,
            input_bits: log(max_input as u64) as u8,
            output_bits: log(max_output as u64) as u8,
            tuple_words: tuple_words as u32,
            components,
            tensor,
        };
        p.validate()?;
        Ok(p)
    }
}
