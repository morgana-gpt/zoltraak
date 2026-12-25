//! Mainnet Osaka execution block validation.
use crate::{
    BlockEnvironment, Clock, Clocked, TailOnly, Wire,
    account::narrow,
    bytes::is_zero,
    channels::*,
    transaction::{Buffer, rlp},
};
use rcs::dsl::build::{
    Builder, CallConvention, Config, Dag, component, component_registry, custom::mul256,
    helpers::*, id, primitives::*,
};

pub mod body;
pub mod fees;
pub mod header;
pub mod requests;
pub mod runner;
pub use header::Header;
pub use runner::{Osaka, Target};

/// The execution witness contains trie nodes shared by every transaction,
/// bytecodes from the pre-state, and consecutive ancestor headers in
/// ascending order, ending with the trusted parent.
pub struct ExecutionWitness {
    pub state: Vec<Vec<u8>>,
    pub codes: Vec<Vec<u8>>,
    pub headers: Vec<Vec<u8>>,
}

/// The body contains raw EIP-2718 envelopes without their RLP wrappers.
pub struct Input {
    pub header: Vec<u8>,
    pub transactions: Vec<Vec<u8>>,
    pub withdrawals: Vec<u8>,
    pub witness: ExecutionWitness,
}

use crate::trie::raw::{Witness, word};
use alloy_rlp::{Error, Header as Rlp, PayloadView};

fn items(mut rlp: &[u8]) -> alloy_rlp::Result<Vec<&[u8]>> {
    let PayloadView::List(fields) = Rlp::decode_raw(&mut rlp)? else {
        return Err(Error::UnexpectedString);
    };
    if !rlp.is_empty() {
        return Err(Error::UnexpectedLength);
    }
    Ok(fields)
}

impl Input {
    /// Split a post-merge execution block. Header, body items and withdrawal
    /// bytes are rechecked by the circuit. No local state database is needed.
    pub fn from_rlp(block: &[u8], witness: ExecutionWitness) -> alloy_rlp::Result<Self> {
        let [header, txs, ommers, withdrawals] = items(block)?
            .try_into()
            .map_err(|_| Error::UnexpectedLength)?;
        if ommers != [0xc0] {
            return Err(Error::Custom("nonempty ommers"));
        }
        let mut transactions = Vec::new();
        for mut envelope in items(txs)? {
            let raw = envelope;
            let data = match Rlp::decode_raw(&mut envelope)? {
                PayloadView::List(_) => raw,
                PayloadView::String(data) if data.first().is_some_and(|&b| b < 128) => data,
                _ => return Err(Error::Custom("invalid typed envelope")),
            };
            transactions.push(data.to_vec());
        }
        Ok(Self {
            header: header.to_vec(),
            transactions,
            withdrawals: withdrawals.to_vec(),
            witness,
        })
    }

    /// Supply the coordinator and WG1 root arguments. Counts guide the
    /// loops, with trie roots and exact RLP consumption checked in-circuit.
    pub fn seed(self) -> alloy_rlp::Result<(crate::Coordinator, [u64; 3])> {
        let ExecutionWitness {
            state,
            codes,
            headers,
        } = self.witness;
        let count = u32::try_from(self.transactions.len()).map_err(|_| Error::Overflow)?;
        let withdrawals = items(&self.withdrawals)?.len();
        if headers.is_empty() || headers.len() > 256 || withdrawals > 16 {
            return Err(Error::UnexpectedLength);
        }
        let parent = items(headers.last().unwrap())?;
        let mut encoded = *parent.get(3).ok_or(Error::UnexpectedLength)?;
        let root = Rlp::decode_bytes(&mut encoded, false)?
            .try_into()
            .map_err(|_| Error::UnexpectedLength)?;
        let mut coordinator = crate::Coordinator {
            prestate: Some(Witness::new(root, state)),
            ..Default::default()
        };
        for code in codes {
            coordinator.supply_code(word(&keccak256::hash(&code)), code);
        }
        let extra = (headers.len() - 1) as u64;
        for data in [self.header]
            .into_iter()
            .chain(headers.into_iter().rev())
            .chain(self.transactions)
            .chain([self.withdrawals])
        {
            coordinator.supply_input(data);
        }
        Ok((coordinator, [count.into(), withdrawals as u64, extra]))
    }
}

/// Public tuple for an accepted parent hash and proposed child hash.
pub fn statement(parent: [u8; 32], child: [u8; 32]) -> Vec<u64> {
    let mut tuple = vec![runner::TAG];
    tuple.extend(word(&parent));
    tuple.extend(word(&child));
    tuple
}
