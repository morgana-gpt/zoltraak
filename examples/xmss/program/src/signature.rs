//! Private data for one synchronous WG1 execution.
use rcs::dsl::build::{U, advice};

pub struct Signature {
    pub index: u32,
    pub randomizer: u128,
    pub chains: [u128; 64],
    pub path: [u128; 32],
}

impl Default for Signature {
    fn default() -> Self {
        Self {
            index: 0,
            randomizer: 0,
            chains: [0; 64],
            path: [0; 32],
        }
    }
}

#[advice(stateful)]
pub fn index_and_randomizer<T: AsRef<Signature>>(s: &mut T) -> (u32, u128) {
    (s.as_ref().index, s.as_ref().randomizer)
}

#[advice(stateful)]
pub fn chain_value<T: AsRef<Signature>>(s: &mut T, i: U<6>) -> u128 {
    s.as_ref().chains[i.words()[0] as usize]
}

#[advice(stateful)]
pub fn sibling<T: AsRef<Signature>>(s: &mut T, height: U<6>) -> u128 {
    s.as_ref().path[height.words()[0] as usize - 1]
}

impl AsRef<Signature> for Signature {
    fn as_ref(&self) -> &Signature {
        self
    }
}
