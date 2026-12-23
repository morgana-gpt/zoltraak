//! Comparison only. The circuit is from RCS e59d6e0, with its original
//! generated per-signature and batch kernels and component numbering.
mod circuit;
mod layout;
mod signature {
    include!(concat!(env!("OUT_DIR"), "/signature.rs"));
}
mod batch {
    include!(concat!(env!("OUT_DIR"), "/batch.rs"));
}

pub fn verifier(profile: rcs::verifier::Profile) -> rcs::Result<rcs::Verifier> {
    let program = rcs::verifier::Program::from_rcs(&circuit::build()?.source, profile)?;
    rcs::Verifier::naive(program)
}

use circuit::{self as components, REGISTRY};
use layout as c;
use lean_xmss::{
    LeanXmssSignature,
    internals::{sig_chain_values, sig_path, sig_randomizer},
};
use rcs::{Error, Result, Statement, dsl::NativeHost, literal_id};
type Frames = Vec<Vec<Vec<u64>>>;
type Claim = [u64; 8];

fn digest(bytes: &[u8; 16]) -> [u64; 2] {
    [
        u64::from_le_bytes(bytes[..8].try_into().unwrap()),
        u64::from_le_bytes(bytes[8..].try_into().unwrap()),
    ]
}

struct Signature<'a> {
    addr: usize,
    claim: &'a Claim,
    signature: &'a LeanXmssSignature,
    sponge: [u64; 25],
    frames: Vec<Vec<Vec<u64>>>,
}
impl NativeHost for Signature<'_> {
    type Error = Error;

    fn advice(&mut self, _: u32, site: &'static str, w: &[u64], out: &mut [u64]) -> Result<()> {
        match (site, w) {
            ("public row", &[addr]) if addr == self.addr as u64 => out.copy_from_slice(self.claim),
            ("leaf index", []) => out[0] = u64::from(self.signature.leaf_index()),
            ("randomizer", &[_]) => out.copy_from_slice(&digest(sig_randomizer(self.signature))),
            ("sibling", &[ctx]) => {
                out.copy_from_slice(&digest(&sig_path(self.signature)[(ctx >> 33) as usize]));
            }
            ("chain values", &[_, block]) => {
                let start = c::CHAIN_STARTS[block as usize];
                let n = c::SINGLE_COUNTS[block as usize];
                out.fill(0);
                for (out, src) in out
                    .as_chunks_mut::<2>()
                    .0
                    .iter_mut()
                    .zip(&sig_chain_values(self.signature)[start..start + n])
                {
                    *out = digest(src);
                }
            }
            ("checksum bytes", &[digits, initial]) => {
                let mut sum = initial;
                let mut bytes = [0; 8];
                for (j, prefix) in bytes.iter_mut().enumerate() {
                    sum += (digits >> (2 * j)) & 3;
                    *prefix = sum as u8;
                }
                out.copy_from_slice(&[u64::from_le_bytes(bytes), sum + ((digits >> 16) & 3)]);
            }
            ("shift digest", &[lo, hi, shift]) => {
                let next = ((u128::from(hi) << 64) | u128::from(lo)) >> shift;
                out.copy_from_slice(&[next as u64, (next >> 64) as u64]);
            }
            ("sponge state", &[token]) => {
                if token & 15 == 0 {
                    out.fill(0);
                } else {
                    out.copy_from_slice(&self.sponge);
                }
            }
            _ => return Err(Error::Statement("XMSS DSL advice request")),
        }
        Ok(())
    }
    fn external(&mut self, _: u32, _: u32, _: &[u64], _: &mut [u64]) -> Result<()> {
        Err(Error::Statement("unknown XMSS witness call"))
    }

    fn push_native_frame(&mut self, owner: u32, component: u32, frame: Vec<u64>) {
        if component as usize == literal_id!(REGISTRY; components::keccak_f)
            && owner as usize == literal_id!(REGISTRY; components::sponge_full)
        {
            self.sponge.copy_from_slice(&frame[..25]);
        }
        self.push_frame(component, frame);
    }

    fn push_frame(&mut self, component: u32, frame: Vec<u64>) {
        self.frames[component as usize].push(frame);
    }
}

// Each signature runs in its own worker. The calls emitted by a batch frame
// correspond to signature and successor jobs already scheduled by the coordinator.
struct BatchFrames<'a>(&'a mut [Vec<Vec<u64>>]);
impl NativeHost for BatchFrames<'_> {
    type Error = Error;
    fn advice(&mut self, _: u32, site: &'static str, args: &[u64], out: &mut [u64]) -> Result<()> {
        out[0] = match (site, args) {
            ("batch end", &[count]) => u64::from(count == 0),
            ("remaining", &[count]) if count != 0 => count - 1,
            _ => return Err(Error::Statement("XMSS batch advice")),
        };
        Ok(())
    }
    fn external(&mut self, _: u32, id: u32, _: &[u64], out: &mut [u64]) -> Result<()> {
        if out.is_empty()
            && [
                literal_id!(REGISTRY; components::batch_next),
                literal_id!(REGISTRY; components::batch_done),
                literal_id!(REGISTRY; components::verify),
            ]
            .contains(&(id as usize))
        {
            Ok(())
        } else {
            Err(Error::Statement("XMSS batch call"))
        }
    }
    fn push_frame(&mut self, id: u32, frame: Vec<u64>) {
        self.0[id as usize].push(frame);
    }
}

pub fn witness(inputs: &[(Claim, &LeanXmssSignature)]) -> Result<(Statement, Frames)> {
    let n = inputs.len();
    let empty = || vec![vec![]; REGISTRY.len()];
    let mut frames = empty();
    let mut root = BatchFrames(&mut frames);
    batch::run(
        literal_id!(REGISTRY; components::entry) as u32,
        &mut root,
        &[n as u64],
    )?;
    batch::run(
        literal_id!(REGISTRY; components::batch_done) as u32,
        &mut root,
        &[n as u64, 0],
    )?;

    let batches = parallel::map_collect(n, |addr| -> Result<Frames> {
        let (claim, signature) = &inputs[addr];
        let mut host = Signature {
            addr,
            claim,
            signature,
            sponge: [0; 25],
            frames: empty(),
        };
        signature::witness_verify_signature(&mut host, [addr as u64])?;
        batch::run(
            literal_id!(REGISTRY; components::batch_next) as u32,
            &mut BatchFrames(&mut host.frames),
            &[addr as u64, (n - addr) as u64],
        )?;
        Ok(host.frames)
    });
    for batch in batches {
        for (dest, mut rows) in frames.iter_mut().zip(batch?) {
            dest.append(&mut rows);
        }
    }
    // The historical entry and read-once boundary, now explicit public L tuples.
    let mut left = vec![vec![
        0,
        literal_id!(REGISTRY; components::entry) as u64,
        n as u64,
    ]];
    left.extend(
        inputs
            .iter()
            .enumerate()
            .map(|(i, (claim, _))| [2, i as u64].into_iter().chain(*claim).collect::<Vec<_>>()),
    );
    let counts = frames
        .iter()
        .map(|f| u32::try_from(f.len()).map_err(|_| Error::Statement("XMSS component count")))
        .collect::<Result<_>>()?;
    Ok((
        Statement {
            left,
            right: vec![],
            counts,
            log_inv_rate: 1,
        },
        frames,
    ))
}
