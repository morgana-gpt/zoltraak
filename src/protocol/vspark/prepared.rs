//! Trusted WGC output, linked into the application just like generated Rust.
//! Never accept these plans from a proof or an untrusted file. Program identity
//! binds the matrix, not the implementation of its evaluation schedules.
use super::{MatrixOpening, Program, VsparkMatrix};
use crate::{Digest, Error, PROTOCOL_VERSION, Protocol, Result, protocol::ProgramStats};
use bincode::Options;
use serde::{Deserialize, Serialize};

#[cfg(feature = "prover")]
use super::{BuiltProgram, Profile, dag::Images, products::Products};

/// Bump for incompatible changes to any embedded plan or its interpretation.
const FORMAT: u32 = 1;
const VERIFY: [u8; 8] = *b"ZVSPVERI";
#[cfg(feature = "prover")]
const PROVE: [u8; 8] = *b"ZVSPPROV";

// The public JSON format omits false mul256 flags. Binary tuples always
// encode both flags and WG2-only keys never carry expanded tensor entries.
#[derive(Serialize, Deserialize)]
#[serde(remote = "Program")]
struct Layout {
    profile: super::Profile,
    input_bits: u8,
    output_bits: u8,
    tuple_words: u32,
    #[serde(with = "components")]
    components: Vec<super::Component>,
    #[serde(skip)]
    tensor: Vec<crate::protocol::Entry>,
}

mod components {
    use super::super::Component;
    use serde::{Deserialize, Deserializer, Serializer};

    pub fn serialize<S: Serializer>(v: &[Component], s: S) -> Result<S::Ok, S::Error> {
        s.collect_seq(v.iter().map(|c| (c.keccak, c.mul256, c.slots)))
    }
    pub fn deserialize<'de, D: Deserializer<'de>>(d: D) -> Result<Vec<Component>, D::Error> {
        Ok(Vec::<(bool, bool, [u32; 2])>::deserialize(d)?
            .into_iter()
            .map(|(keccak, mul256, slots)| Component {
                keccak,
                mul256,
                slots,
            })
            .collect())
    }
}

#[derive(Serialize, Deserialize)]
#[serde(bound(deserialize = "'de: 'static"))]
struct Verification {
    #[serde(with = "Layout")]
    program: Program,
    digest: [u8; 32],
    sizes: ProgramStats,
    point: MatrixOpening,
    fresh: MatrixOpening,
    entry_paths: Vec<usize>,
}

#[cfg(feature = "prover")]
#[derive(Serialize, Deserialize)]
struct Proving {
    products: Products,
    forward: Images,
    transpose: Images,
    channels: Vec<crate::protocol::ChannelStats>,
}

fn invalid(e: impl std::fmt::Display) -> Error {
    Error::Description(format!("generated V-SPARK key: {e}"))
}

#[cfg(feature = "prover")]
fn encode(kind: [u8; 8], id: Digest, plan: &impl Serialize) -> Result<Vec<u8>> {
    let mut bytes = kind.to_vec();
    bytes.extend(FORMAT.to_le_bytes());
    bytes.extend(PROTOCOL_VERSION.to_le_bytes());
    bytes.extend(id.0);
    bincode::DefaultOptions::new()
        .serialize_into(&mut bytes, plan)
        .map_err(invalid)?;
    Ok(bytes)
}

fn decode<T: Deserialize<'static>>(bytes: &'static [u8], kind: [u8; 8]) -> Result<(Digest, T)> {
    let (header, body) = bytes
        .split_at_checked(48)
        .ok_or_else(|| invalid("truncated header"))?;
    if header[..8] != kind
        || header[8..12] != FORMAT.to_le_bytes()
        || header[12..16] != PROTOCOL_VERSION.to_le_bytes()
    {
        return Err(invalid("wrong kind, format or protocol version"));
    }
    let plan = bincode::DefaultOptions::new()
        .reject_trailing_bytes()
        .deserialize(body)
        .map_err(invalid)?;
    Ok((Digest(header[16..].try_into().unwrap()), plan))
}

impl Protocol {
    /// Compile the common verification data and the additional WG2 proving plans once.
    #[cfg(feature = "prover")]
    pub fn prepare_vspark(built: &BuiltProgram, profile: Profile) -> Result<(Vec<u8>, Vec<u8>)> {
        let (matrix, channels) = VsparkMatrix::wg2_only(built, profile, 3)?;
        matrix.program.validate()?;
        let id = crate::protocol::key::identity(&matrix);
        let common = Verification {
            program: matrix.program,
            digest: matrix.digest.0,
            sizes: matrix.sizes,
            point: matrix.point,
            fresh: matrix.fresh,
            entry_paths: built.paths(built.root).to_vec(),
        };
        let extra = Proving {
            products: matrix.products,
            forward: matrix.forward,
            transpose: matrix.transpose,
            channels: channels.map_err(Error::Statement)?,
        };
        Ok((encode(VERIFY, id, &common)?, encode(PROVE, id, &extra)?))
    }

    /// Load trusted, embedded WGC output. The component names borrow the static bytes.
    /// This checks version and key pairing, not the authenticity of the plans.
    pub fn load_vspark(
        verification: &'static [u8],
        #[cfg(feature = "prover")] proving: &'static [u8],
    ) -> Result<(Self, Vec<usize>)> {
        let (id, common) = decode::<Verification>(verification, VERIFY)?;
        let n = common.program.components.len();
        if !common.program.tensor.is_empty()
            || common.sizes.components.len() != n
            || common.entry_paths.is_empty()
            || common.entry_paths.iter().any(|&i| i >= n)
        {
            return Err(invalid("invalid component layout"));
        }
        #[cfg(feature = "prover")]
        let extra = {
            let (other, plan) = decode::<Proving>(proving, PROVE)?;
            if other != id || plan.channels.len() != n {
                return Err(invalid("mismatched proving plan"));
            }
            plan
        };
        let key = Self::new(VsparkMatrix {
            program: common.program,
            digest: Digest(common.digest),
            sizes: common.sizes,
            point: common.point,
            fresh: common.fresh,
            #[cfg(feature = "prover")]
            products: extra.products,
            #[cfg(feature = "prover")]
            forward: extra.forward,
            #[cfg(feature = "prover")]
            transpose: extra.transpose,
        })?;
        if key.program_id() != id {
            return Err(invalid("mismatched program identity"));
        }
        #[cfg(feature = "prover")]
        let key = Self {
            wg2_only: Some(Ok(extra.channels)),
            ..key
        };
        Ok((key, common.entry_paths))
    }
}

// The upstream field has no serde dependency. Encode its documented limb
// representation without copying the input vectors or relying on Rust ABI.
#[cfg(feature = "prover")]
pub(super) mod arena {
    use super::super::F128;
    use serde::{Deserialize, Deserializer, Serializer};

    pub fn serialize<S: Serializer>(v: &[F128], s: S) -> Result<S::Ok, S::Error> {
        s.collect_seq(v.iter().copied().map(u128::from))
    }
    pub fn deserialize<'de, D: Deserializer<'de>>(d: D) -> Result<Vec<F128>, D::Error> {
        Ok(Vec::<u128>::deserialize(d)?
            .into_iter()
            .map(F128::from)
            .collect())
    }
}

#[cfg(feature = "prover")]
pub(super) mod weighted {
    use super::super::F128;
    use serde::{Deserialize, Deserializer, Serializer};
    type Weight = (usize, usize, F128);

    pub fn serialize<S: Serializer>(v: &[Weight], s: S) -> Result<S::Ok, S::Error> {
        s.collect_seq(v.iter().map(|&(i, j, w)| (i, j, u128::from(w))))
    }
    pub fn deserialize<'de, D: Deserializer<'de>>(d: D) -> Result<Vec<Weight>, D::Error> {
        Ok(Vec::<(usize, usize, u128)>::deserialize(d)?
            .into_iter()
            .map(|(i, j, w)| (i, j, F128::from(w)))
            .collect())
    }
}
