//! One raw-word primary commitment, with native-word and Boolean-only opening views.
//! The legacy instance-first local engines are reused; their transposed bit
//! planes are uncommitted preprocessing, never the physical PCS word table.
use super::{
    Channel, Header, SparseProgram, Verifier, execution,
    protocol::{CommitmentTranscript, Scalar, Transcript},
    quadratic,
    round_matrix::Projections,
    shape::{Shape, log},
    sumcheck,
    tensor::Operands,
    tiling::LocalPoint,
};
use crate::{
    Digest, E, K, Result,
    description::{FieldAffine, FieldRow, Relation, WordSource},
    dsl::word::{Compiled, link::Boundary, single_tiling::StockMixedProgram},
    error::transcript_control,
    transcript::{ONE, ProofTranscript, ZERO, eq_eval, eq_index},
    word_chiplets::primary::{PrimaryLayout, intervals},
};
use std::{
    collections::BTreeMap,
    ops::ControlFlow::{Break, Continue},
};

const DOMAIN: &[u8] = b"Zoltraak/raw-word-primary/native-and-Boolean-only-ring/v1\0";
fn invalid(message: impl Into<String>) -> crate::Error {
    crate::Error::new(
        crate::ErrorPath::Description,
        crate::ErrorType::MustNotHappen,
        message.into(),
    )
}

/// Every term index is a BACKEND raw-word coordinate, including words used
/// by Boolean rows. These rows never reconstruct a source word from bits.
pub(super) struct NativeComponent {
    pub rows: Vec<FieldRow>,
    pub packets: [Vec<Vec<FieldAffine>>; 2],
}

pub struct RawWordProgram {
    pub(super) stock: StockMixedProgram,
    pub(super) native_key: Verifier,
    pub(super) primary: PrimaryLayout,
    pub(super) boolean_words: Vec<u32>,
    pub(super) has_boolean: bool,
    pub(super) local_header: Header,
    pub(super) id: Digest,
    pub(super) public_digest: Digest,
}

#[derive(Clone, Debug, serde::Serialize, serde::Deserialize)]
pub struct RawWordProof {
    pub bytes: crate::Proof,
}

pub(super) struct CopyPiece {
    /// In words for the native view; in bits for the Boolean view.
    pub base: usize,
    pub point: Vec<E>,
    pub scale: E,
}

fn field(constant: E, terms: impl IntoIterator<Item = (u32, E)>) -> FieldAffine {
    let mut combined = BTreeMap::<u32, E>::new();
    for (column, value) in terms {
        *combined.entry(column).or_insert(ZERO) += value;
    }
    FieldAffine {
        constant: [constant.c0, constant.c1],
        terms: combined
            .into_iter()
            .filter(|(_, value)| *value != ZERO)
            .map(|(column, value)| (column, [value.c0, value.c1]))
            .collect(),
    }
}
fn canonical(form: &FieldAffine) -> FieldAffine {
    field(
        E::new(form.constant[0], form.constant[1]),
        form.terms
            .iter()
            .map(|&(column, [lo, hi])| (column, E::new(lo, hi))),
    )
}
fn expand_legacy(form: &FieldAffine, prefix: u32) -> FieldAffine {
    field(
        E::new(form.constant[0], form.constant[1]),
        form.terms.iter().flat_map(|&(column, [lo, hi])| {
            let coefficient = E::new(lo, hi);
            if column < prefix {
                (0..64)
                    .map(|bit| (column * 64 + bit, coefficient * K(1u64 << bit)))
                    .collect::<Vec<_>>()
            } else {
                vec![(prefix * 64 + column - prefix, coefficient)]
            }
        }),
    )
}

/// Recover a K-affine map from the public legacy bit image, and check every
/// basis vector. An arbitrary GF(2)-linear map must NOT be called K-linear.
fn packet_word(word: &WordSource, width: u32) -> Result<FieldAffine> {
    match word {
        WordSource::Constant(value) => Ok(field(E::new(*value, 0), [])),
        WordSource::Witness(column) if *column < width => Ok(field(ZERO, [(*column, ONE)])),
        WordSource::Witness(_) => Err(invalid("raw primary packet column")),
        WordSource::Affine(bits) => {
            if bits.len() > 64 {
                return Err(invalid("raw primary packet bit width"));
            }
            let mut constant = 0u64;
            let mut maps = BTreeMap::<u32, [u64; 64]>::new();
            for (output, bit) in bits.iter().enumerate() {
                if bit.constant {
                    constant ^= 1u64 << output;
                }
                for &input in &bit.terms {
                    let column = input / 64;
                    if column >= width {
                        return Err(invalid("raw primary packet bit column"));
                    }
                    maps.entry(column).or_insert([0; 64])[(input % 64) as usize] ^= 1u64 << output;
                }
            }
            let mut terms = vec![];
            for (column, images) in maps {
                let coefficient = images[0];
                for (bit, &image) in images.iter().enumerate() {
                    if image != (K(coefficient) * K(1u64 << bit)).0 {
                        return Err(invalid("packet bit map is not a native K-affine word map"));
                    }
                }
                terms.push((column, E::new(coefficient, 0)));
            }
            Ok(field(E::new(constant, 0), terms))
        }
    }
}

fn emit(
    entries: &mut Vec<super::Entry>,
    component: u32,
    channel: Channel,
    row: usize,
    form: &FieldAffine,
) -> Result<()> {
    let row = u32::try_from(row).map_err(|_| invalid("raw primary matrix row"))?;
    let mut push = |column, coefficient: [u64; 2]| {
        if coefficient != [0, 0] {
            entries.push(super::Entry {
                component,
                channel,
                row,
                column,
                coefficient,
            });
        }
    };
    push(None, form.constant);
    for &(column, coefficient) in &form.terms {
        push(Some(column), coefficient);
    }
    Ok(())
}

impl RawWordProgram {
    pub fn new(
        sources: &[Compiled],
        counts: &[u32],
        boundary: &Boundary,
        log_inv_rate: u32,
    ) -> Result<Self> {
        let stock = StockMixedProgram::new(sources, counts, boundary, log_inv_rate)?;
        let widths: Vec<_> = stock
            .source()
            .components
            .iter()
            .map(|component| component.witness_words)
            .collect();
        let primary = PrimaryLayout::compile(&widths, &stock.statement().counts)?;
        for tile in primary.tiles() {
            if !tile.source_offset.is_multiple_of(tile.words()) {
                return Err(invalid("raw primary tile is not whole-word aligned"));
            }
        }
        let mut boolean_words = vec![];
        let mut metadata = vec![];
        let mut has_boolean = false;
        for (index, component) in stock.source().components.iter().enumerate() {
            let (prefix, legacy_rows) = match &component.relation {
                Relation::R1cs { .. } => (component.witness_words, vec![]),
                Relation::MixedR1cs {
                    boolean_words,
                    rows,
                    ..
                } => (*boolean_words, rows.clone()),
                Relation::FieldR1cs { rows } => (0, rows.clone()),
                _ => return Err(invalid("raw primary accelerator ABI not yet implemented")),
            };
            let rows = if index < stock.lowered_locals().len() {
                stock.lowered_locals()[index].native_word_rows.clone()
            } else {
                legacy_rows.clone()
            };
            if rows.len() != legacy_rows.len()
                || rows.iter().zip(&legacy_rows).any(|(native, legacy)| {
                    native
                        .iter()
                        .zip(legacy)
                        .any(|(native, legacy)| expand_legacy(native, prefix) != canonical(legacy))
                })
            {
                return Err(invalid(
                    "native raw-word rows disagree with legacy local equations",
                ));
            }
            if rows
                .iter()
                .flatten()
                .flat_map(|form| &form.terms)
                .any(|(column, _)| *column >= component.witness_words)
            {
                return Err(invalid("native raw-word equation column"));
            }
            if stock.statement().counts[index] != 0
                && component
                    .local_r1cs()
                    .is_some_and(|layer| !layer.left.is_empty())
            {
                has_boolean = true;
            }
            let packets = [&component.left, &component.right].map(|packets| {
                packets
                    .iter()
                    .map(|packet| {
                        packet
                            .iter()
                            .map(|word| packet_word(word, component.witness_words))
                            .collect()
                    })
                    .collect::<Result<Vec<_>>>()
            });
            let [left, right] = packets;
            metadata.push(NativeComponent {
                rows,
                packets: [left?, right?],
            });
            boolean_words.push(prefix);
        }
        let legacy = stock.verifier().program();
        let stride = 1usize << legacy.words();
        let mut tensor = vec![];
        for (component, maps) in metadata.iter().enumerate() {
            for (row, forms) in maps.rows.iter().enumerate() {
                for (channel, form) in [Channel::A, Channel::B, Channel::C].into_iter().zip(forms) {
                    emit(&mut tensor, component as u32, channel, row, form)?;
                }
            }
            for (side, channel) in [Channel::Left, Channel::Right].into_iter().enumerate() {
                for (slot, packet) in maps.packets[side].iter().enumerate() {
                    for (word, form) in packet.iter().enumerate() {
                        let row = slot
                            .checked_mul(stride)
                            .and_then(|row| row.checked_add(word))
                            .ok_or_else(|| invalid("raw primary packet matrix row overflow"))?;
                        emit(&mut tensor, component as u32, channel, row, form)?;
                    }
                }
            }
        }
        let native_key = Verifier::from_sparse(SparseProgram {
            profile: legacy.profile,
            entry: legacy.entry,
            input_bits: log(u64::from(*widths.iter().max().unwrap())) as u8,
            output_bits: legacy.output_bits,
            tuple_words: legacy.tuple_words,
            components: legacy
                .components
                .iter()
                .map(|component| super::Component {
                    view: super::View::Word,
                    boolean_words: None,
                    keccak: false,
                    mul256: false,
                    slots: component.slots,
                })
                .collect(),
            tensor,
            subcircuits: vec![],
        })?;
        if has_boolean && legacy.input_bits < 6 {
            return Err(invalid("Boolean source axis has no bit coordinate"));
        }
        let local_header = Header {
            word_bits: log(primary.word_count() as u64) as u8,
            instance_bits: log(u64::from(*stock.statement().counts.iter().max().unwrap()))
                .max(legacy.profile.boolean.low()) as u8,
            tiles: vec![],
            final_times: vec![],
        };
        let mut context = DOMAIN.to_vec();
        context.extend(stock.verifier().program_id().0);
        context.extend(native_key.program_id().0);
        context.extend(stock.statement().transcript_bytes());
        serde_json::to_writer(&mut context, &primary.tiles())?;
        serde_json::to_writer(&mut context, &boolean_words)?;
        for local in stock.lowered_locals() {
            serde_json::to_writer(&mut context, &local.backend_to_original())?;
        }
        let id = Digest(keccak256::hash(&context));
        let mut public = DOMAIN.to_vec();
        public.extend(local_header.digest(stock.statement()).0);
        public.extend(id.0);
        let public_digest = Digest(keccak256::hash(&public));
        Ok(Self {
            stock,
            native_key,
            primary,
            boolean_words,
            has_boolean,
            local_header,
            id,
            public_digest,
        })
    }
    pub fn program_id(&self) -> Digest {
        self.id
    }
    pub fn boolean_ring_claims(&self) -> usize {
        usize::from(self.has_boolean)
    }
    pub fn primary_word_count(&self) -> usize {
        self.primary.word_count()
    }
    pub fn primary_tiles(&self) -> &[crate::word_chiplets::primary::PrimaryTile] {
        self.primary.tiles()
    }
    pub fn stock_reference(&self) -> &StockMixedProgram {
        &self.stock
    }

    pub(super) fn operands(ops: &Operands, boolean: bool) -> Operands {
        let mut out = ops.clone();
        for (channel, scale) in out.scales.iter_mut().enumerate() {
            if ((3..6).contains(&channel)) != boolean {
                *scale = ZERO;
            }
        }
        out
    }
    pub(super) fn pieces(&self, point: &LocalPoint, boolean: bool) -> Result<Vec<CopyPiece>> {
        let mut out = vec![];
        for tile in self.primary.tiles() {
            let component = tile.component as usize;
            let b = tile.visit_log as usize;
            if b > point.y.len() {
                return Err(invalid("raw tiling instance point dimension"));
            }
            let component_scale = eq_index(&point.z, component)
                * eq_index(&point.y[b..], (tile.visit_start >> tile.visit_log) as usize);
            if !boolean {
                let a = tile.word_log as usize;
                if a > point.a.len() {
                    return Err(invalid("raw tiling native column point dimension"));
                }
                out.push(CopyPiece {
                    base: tile.source_offset,
                    point: [&point.y[..b], &point.a[..a]].concat(),
                    scale: component_scale
                        * eq_index(&point.a[a..], (tile.word_start >> tile.word_log) as usize),
                });
            } else {
                if point.a.len() < 6 {
                    return Err(invalid("raw tiling Boolean point dimension"));
                }
                let end = (u64::from(tile.word_start) + (1u64 << tile.word_log))
                    .min(u64::from(self.boolean_words[component]));
                if end <= u64::from(tile.word_start) {
                    continue;
                }
                for interval in intervals((end - u64::from(tile.word_start)) as u32) {
                    let a = interval.log_size as usize;
                    if 6 + a > point.a.len() {
                        return Err(invalid("raw tiling Boolean column point dimension"));
                    }
                    let start = tile.word_start + interval.start;
                    let base = tile.source_offset + ((interval.start as usize) << tile.visit_log);
                    out.push(CopyPiece {
                        base: base
                            .checked_mul(64)
                            .ok_or_else(|| invalid("raw bit-copy address overflow"))?,
                        point: [&point.a[..6], &point.y[..b], &point.a[6..6 + a]].concat(),
                        scale: component_scale
                            * eq_index(&point.a[6 + a..], (start >> interval.log_size) as usize),
                    });
                }
            }
        }
        Ok(out)
    }
    pub(super) fn copy_weight(pieces: &[CopyPiece], point: &[E]) -> Result<E> {
        let mut out = ZERO;
        for piece in pieces {
            if piece.point.len() > point.len() {
                return Err(invalid("raw copy terminal point dimension"));
            }
            out += piece.scale
                * eq_eval(&piece.point, &point[..piece.point.len()])
                * eq_index(&point[piece.point.len()..], piece.base >> piece.point.len());
        }
        Ok(out)
    }

    pub fn verify(&self, proof: &RawWordProof) -> bool {
        self.verify_inner(proof).is_continue()
    }
    fn verify_inner(&self, proof: &RawWordProof) -> super::Verification<()> {
        let Some((&lanes, bytes)) = proof.bytes.split_last() else {
            return Break(());
        };
        let lanes = usize::from(lanes);
        if !(1..=1 << leanvm_verifier::INITIAL_FOLDING_FACTOR).contains(&lanes) {
            return Break(());
        }
        let statement = self.stock.statement();
        let Continue(legacy_shape) =
            Shape::new(self.stock.verifier(), statement, &self.local_header)
        else {
            return Break(());
        };
        let Continue(native_shape) = Shape::new(&self.native_key, statement, &self.local_header)
        else {
            return Break(());
        };
        let mut transcript = ProofTranscript::new(bytes, self.id, self.public_digest, true);
        let root =
            transcript.commit_stack(legacy_shape.stack, statement.log_inv_rate as usize, lanes)?;
        let ood = transcript.read_ood(legacy_shape.stack)?;
        let gates = quadratic::reduce(
            &mut transcript,
            &legacy_shape,
            None,
            &mut Projections::default(),
        )?;
        let native = execution::contract(
            &mut transcript,
            &native_shape,
            gates.native_value,
            gates.y.clone(),
            gates.z0.clone(),
            Self::operands(&gates.operands, false),
        )?;
        if !self.native_key.decide_fresh(&native.tensor) {
            return Break(());
        }
        let native_pieces = match self.pieces(&native.witness_point, false) {
            Ok(pieces) => pieces,
            Err(_) => return Break(()),
        };
        let width = usize::from(self.local_header.word_bits);
        let check = sumcheck::verify(&mut transcript, native.witness_value, width, 2)?;
        let native_value = Transcript::next_scalar(&mut transcript)?;
        let weight = match Self::copy_weight(&native_pieces, &check.point) {
            Ok(value) => value,
            Err(_) => return Break(()),
        };
        transcript.check_equal(
            check.value,
            weight * native_value,
            "raw native primary tiling",
        )?;
        let mut native_point = check.point;
        native_point.resize(legacy_shape.stack, ZERO);
        let native_claim: leanvm_verifier::StackClaim<'static> = (
            Box::new(move |point| eq_eval(&native_point, point)),
            native_value,
        );
        let mut claims = vec![];
        if self.has_boolean {
            let boolean = execution::contract(
                &mut transcript,
                &legacy_shape,
                gates.boolean_value,
                gates.y,
                gates.z0,
                Self::operands(&gates.operands, true),
            )?;
            if !self.stock.verifier().decide_fresh(&boolean.tensor) {
                return Break(());
            }
            let pieces = match self.pieces(&boolean.witness_point, true) {
                Ok(pieces) => pieces,
                Err(_) => return Break(()),
            };
            let check = sumcheck::verify(&mut transcript, boolean.witness_value, width + 6, 2)?;
            let bit_value = Transcript::next_scalar(&mut transcript)?;
            let weight = match Self::copy_weight(&pieces, &check.point) {
                Ok(value) => value,
                Err(_) => return Break(()),
            };
            transcript.check_equal(
                check.value,
                weight * bit_value,
                "raw Boolean primary tiling",
            )?;
            let slices = Transcript::next_scalars(&mut transcript, 64)?;
            transcript.check_equal(
                bit_value,
                E::dot(&E::eq_kernel(&check.point[..6]), &slices),
                "raw Boolean slices",
            )?;
            let word_point = check.point[6..].to_vec();
            let (target, ring_weight) = transcript_control(
                leanvm_verifier::ring_switch::ring_switch(word_point, &slices, &mut transcript),
            )?;
            claims.push((
                Box::new(move |point: &[E]| {
                    ring_weight(&point[..width]) * eq_index(&point[width..], 0)
                }) as Box<dyn Fn(&[E]) -> E>,
                target,
            ));
        } else {
            transcript.check_equal(gates.boolean_value, ZERO, "absent Boolean image target")?;
            // The ordinary factored PCS entry uses its batching grind, with
            // no Phi challenges or 64-slice Boolean transcript.
            transcript_control(transcript.grind_check(leanvm_verifier::BATCH_GRINDING_BITS))?;
        }
        claims.push(native_claim);
        claims.push(ood);
        transcript_control(leanvm_verifier::verify_stacked_opening(
            &mut transcript,
            root,
            legacy_shape.stack,
            lanes,
            statement.log_inv_rate as usize,
            &claims,
        ))?;
        transcript_control(transcript.finish())?;
        Continue(())
    }
}
