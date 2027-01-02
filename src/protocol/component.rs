//! A lowered component has ordinary tensor rows or exactly one fixed relation.
use super::{Program, keccak, shape::log};
use crate::CustomComponent;
use serde::{Deserialize, Serialize, Serializer};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize)]
#[serde(try_from = "EncodedComponent")]
pub struct Component {
    pub custom: Option<CustomComponent>,
    /// Number of left and right permutation slots per invocation.
    pub slots: [u32; 2],
}

impl Component {
    pub fn is_keccak(self) -> bool {
        self.custom == Some(CustomComponent::Keccak)
    }

    pub fn is_mul256(self) -> bool {
        self.custom == Some(CustomComponent::Mul256)
    }
}

impl Program {
    pub(super) fn custom_ports(&self) -> impl Iterator<Item = (usize, CustomComponent)> {
        self.components
            .iter()
            .enumerate()
            .filter_map(|(id, c)| Some((id, c.custom?)))
    }
}

impl CustomComponent {
    /// Bit positions of the two endpoints in the committed component.
    /// Keccak leaves room for a private midpoint and power-of-two padding.
    fn endpoints(self) -> [usize; 2] {
        match self {
            Self::Keccak => [keccak::INPUT, keccak::OUTPUT],
            Self::Mul256 => [0, self.port_bits()],
        }
    }

    /// End of the last endpoint, including any gaps in the local bit axis.
    pub(super) fn input_extent(self) -> usize {
        self.endpoints()[1] + self.port_bits()
    }

    pub(crate) fn input_axis_bits(self) -> u8 {
        log(self.input_extent() as u64) as u8
    }

    /// Map a committed endpoint back to its word in the WG2 frame.
    /// Private checkpoints come from the backend and never enter the frame.
    #[cfg(feature = "prover")]
    pub(super) fn frame_word(self, column: usize) -> usize {
        let [input, output] = self.endpoints();
        let [first, second] = self.frame_order(input, output);
        let bits = self.port_bits();
        if (first..first + bits).contains(&column) {
            (column - first) / 64
        } else {
            debug_assert!((second..second + bits).contains(&column));
            (bits + column - second) / 64
        }
    }

    pub(super) fn committed_bits(self) -> usize {
        match self {
            Self::Keccak => keccak::STATES.len() * self.port_bits(),
            Self::Mul256 => self.frame_words() * 64,
        }
    }

    /// One source bit offset per 64-bit lane after the tag and component ID.
    pub(super) fn port_lanes(self) -> impl Iterator<Item = usize> {
        self.endpoints()
            .into_iter()
            .flat_map(move |start| (start..start + self.port_bits()).step_by(64))
    }
}

// Keep the public JSON and prepared binary key encodings stable. Only JSON
// omits a false Mul256 flag. Reject conflicting flags at the format boundary.
#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct EncodedComponent {
    keccak: bool,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    mul256: bool,
    slots: [u32; 2],
}

impl TryFrom<EncodedComponent> for Component {
    type Error = &'static str;
    fn try_from(c: EncodedComponent) -> Result<Self, Self::Error> {
        let custom = match (c.keccak, c.mul256) {
            (false, false) => None,
            (true, false) => Some(CustomComponent::Keccak),
            (false, true) => Some(CustomComponent::Mul256),
            (true, true) => return Err("component has two fixed relations"),
        };
        Ok(Self {
            custom,
            slots: c.slots,
        })
    }
}

impl Serialize for Component {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        let keccak = self.is_keccak();
        let mul256 = self.is_mul256();
        if serializer.is_human_readable() {
            EncodedComponent {
                keccak,
                mul256,
                slots: self.slots,
            }
            .serialize(serializer)
        } else {
            (keccak, mul256, self.slots).serialize(serializer)
        }
    }
}
