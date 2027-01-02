//! Component relations, public statements and source program validation.
//! JSON is the interchange format; serializing this structure is canonical.

use crate::{CustomComponent, Error, Result};
use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct AffineBit {
    pub constant: bool,
    pub terms: Vec<u32>,
}

impl AffineBit {
    pub fn wire(i: u32) -> Self {
        Self {
            constant: false,
            terms: vec![i],
        }
    }
    pub fn constant(value: bool) -> Self {
        Self {
            constant: value,
            terms: Vec::new(),
        }
    }
    pub fn xor(mut self, other: Self) -> Self {
        self.constant ^= other.constant;
        for term in other.terms {
            match self.terms.iter().position(|&i| i == term) {
                Some(i) => {
                    self.terms.swap_remove(i);
                }
                None => self.terms.push(term),
            }
        }
        self.terms.sort_unstable();
        self
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Layer {
    pub left: Vec<AffineBit>,
    pub right: Vec<AffineBit>,
    pub add: Vec<AffineBit>,
}

/// A coefficient in the challenge field, in the public (c0, c1) tower basis.
/// A witness word is embedded in the low limb.
pub type ExtensionCoefficient = [u64; 2];

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct FieldAffine {
    pub constant: ExtensionCoefficient,
    pub terms: Vec<(u32, ExtensionCoefficient)>,
}

/// Each row asserts A(w) B(w) + C(w) = 0 in F2^128.
pub type FieldRow = [FieldAffine; 3];

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum WordSource {
    Witness(u32),
    Constant(u64),
    /// Little-endian output bits. Omitted high bits are zero.
    Affine(Vec<AffineBit>),
}

impl WordSource {
    pub fn bit(&self, bit: usize) -> AffineBit {
        match self {
            Self::Witness(word) => AffineBit::wire(64 * word + bit as u32),
            Self::Constant(value) => AffineBit::constant(value >> bit & 1 != 0),
            Self::Affine(rows) => rows.get(bit).cloned().unwrap_or_default(),
        }
    }

    /// Evaluate the public map, useful to construct tuple arguments in a host program.
    pub fn evaluate(&self, words: &[u64]) -> u64 {
        match self {
            Self::Witness(word) => words[*word as usize],
            Self::Constant(value) => *value,
            Self::Affine(rows) => rows.iter().enumerate().fold(0, |out, (b, row)| {
                let value = row.terms.iter().fold(row.constant, |value, &i| {
                    value ^ (words[i as usize / 64] >> (i % 64) & 1 != 0)
                });
                out | (u64::from(value) << b)
            }),
        }
    }
}

/// Tuple words are combined with independently sampled challenges.
pub type Tuple = Vec<WordSource>;

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Component {
    pub witness_words: u32,
    pub relation: Relation,
    /// Calls and produced RAM states.
    pub left: Vec<Tuple>,
    /// Component inputs and consumed RAM states.
    pub right: Vec<Tuple>,
}

/// Each Keccak component receives the fixed 25 input and 25 output lanes through its call port.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case", tag = "kind", deny_unknown_fields)]
pub enum Relation {
    R1cs { constraints: Layer },
    Keccak,
    Mul256,
    FieldR1cs { rows: Vec<FieldRow> },
}

impl Component {
    pub fn local_r1cs(&self) -> Option<&Layer> {
        match &self.relation {
            Relation::R1cs { constraints } => Some(constraints),
            _ => None,
        }
    }

    pub fn custom(&self) -> Option<CustomComponent> {
        match self.relation {
            Relation::Keccak => Some(CustomComponent::Keccak),
            Relation::Mul256 => Some(CustomComponent::Mul256),
            Relation::R1cs { .. } | Relation::FieldR1cs { .. } => None,
        }
    }
}
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Program {
    pub version: u32,
    pub entry: u32,
    pub components: Vec<Component>,
}

/// The application supplies the public tuples to append to each side of
/// the component permutation. Each inner vector is one tuple in wire order.
/// The permutation zero-extends each tuple to the program's width. The
/// transcript binds the supplied word count, including explicit high zeros.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Statement {
    pub counts: Vec<u32>,
    pub left: Vec<Vec<u64>>,
    pub right: Vec<Vec<u64>>,
    pub log_inv_rate: u32,
}

impl Program {
    pub fn to_json(&self) -> Result<String> {
        Ok(serde_json::to_string(self)?)
    }
    pub fn from_json(s: &str) -> Result<Self> {
        let p: Self = serde_json::from_str(s)?;
        p.validate()?;
        Ok(p)
    }
    pub fn validate(&self) -> Result<()> {
        let bad = |s: &str| Error::Description(s.into());
        if self.version != crate::PROTOCOL_VERSION
            || self.components.is_empty()
            || self.entry as usize >= self.components.len()
        {
            return Err(bad("version, components, or entry"));
        }
        if self
            .components
            .iter()
            .filter(|c| c.custom() == Some(CustomComponent::Mul256))
            .count()
            > 1
        {
            return Err(bad("multiple Mul256 components"));
        }
        for (id, c) in self.components.iter().enumerate() {
            if let Some(kind) = c.custom()
                && *c != kind.callable(id)
            {
                return Err(bad("invalid fixed call port"));
            }
            if c.witness_words == 0 {
                return Err(bad("empty witness"));
            }
            let witness_bits = u64::from(c.witness_words) * 64;
            if witness_bits > 1u64 << 32 {
                return Err(bad("frame exceeds bit column index"));
            }
            if let Some(layer) = c.local_r1cs()
                && (layer.left.len() != layer.right.len()
                    || layer.left.len() != layer.add.len()
                    || layer
                        .left
                        .iter()
                        .chain(&layer.right)
                        .chain(&layer.add)
                        .flat_map(|r| &r.terms)
                        .any(|&i| u64::from(i) >= witness_bits))
            {
                return Err(bad("local R1CS matrix dimensions"));
            }
            if let Relation::FieldR1cs { rows } = &c.relation {
                if rows.is_empty()
                    || rows
                        .iter()
                        .flatten()
                        .flat_map(|row| &row.terms)
                        .any(|&(column, _)| column >= c.witness_words)
                {
                    return Err(bad("field R1CS matrix dimensions"));
                }
            }
            for port in c.left.iter().chain(&c.right) {
                if port.is_empty()
                    || port.iter().any(|s| match s {
                        WordSource::Witness(i) => *i >= c.witness_words,
                        WordSource::Constant(_) => false,
                        WordSource::Affine(rows) => {
                            rows.len() > 64
                                || rows.iter().any(|row| {
                                    row.terms.iter().any(|&i| u64::from(i) >= witness_bits)
                                })
                        }
                    })
                {
                    return Err(bad("selection matrix index"));
                }
            }
        }
        Ok(())
    }
}

impl Statement {
    /// The key fixes the component count, so trailing zero counts are implicit.
    /// Prefix each side and tuple with its length so recursive programs can
    /// emit a fixed number of words per tuple regardless of its values.
    pub fn transcript_bytes(&self) -> Vec<u8> {
        let mut bytes = b"RCSST016".to_vec();
        let mut word = |v: u64| bytes.extend(v.to_le_bytes());
        let used = self
            .counts
            .iter()
            .rposition(|&n| n != 0)
            .map_or(0, |i| i + 1);
        word(used as u64);
        for &n in &self.counts[..used] {
            word(n.into());
        }
        for side in [&self.left, &self.right] {
            word(side.len() as u64);
            for tuple in side {
                word(tuple.len() as u64);
                for &value in tuple {
                    word(value);
                }
            }
        }
        word(self.log_inv_rate.into());
        bytes
    }
}

#[cfg(test)]
mod tests {
    use super::Statement;

    #[test]
    fn transcript_preserves_tuple_and_side_boundaries() {
        let mut st = Statement {
            counts: vec![3, 0],
            left: vec![vec![7], vec![8, 0]],
            right: vec![vec![]],
            log_inv_rate: 1,
        };
        let encoded = st.transcript_bytes();
        // Counts, left tuples, right tuples, then log_inv_rate.
        let words = [1u64, 3, 2, 1, 7, 2, 8, 0, 1, 0, 1];
        assert_eq!(&encoded[..8], b"RCSST016");
        assert_eq!(&encoded[8..], words.map(u64::to_le_bytes).as_flattened());

        // The concatenated payload is identical in all three statements.
        st.left = vec![vec![7, 8], vec![0]];
        assert_ne!(encoded, st.transcript_bytes());
        st.left = vec![vec![7]];
        st.right.insert(0, vec![8, 0]);
        assert_ne!(encoded, st.transcript_bytes());
    }
}
