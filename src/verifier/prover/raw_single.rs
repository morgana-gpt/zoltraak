//! Reuse the existing local engines, then authenticate their two source views
//! against one raw-word primary commitment. No per-chiplet gather is present.
use super::*;
use crate::verifier::raw_single::{CopyPiece, RawWordProgram, RawWordProof};
use pcs::stack_open::{RingSwitchOpen, ScaledPointWeight, StackClaim};

fn failed(message: &str) -> crate::Error {
    crate::Error::must_not_happen(crate::ErrorPath::Proving, message)
}
fn piece(piece: CopyPiece) -> tiles::Piece {
    tiles::Piece {
        base: piece.base,
        point: native_point(&piece.point),
        scale: native(piece.scale),
    }
}

impl RawWordProgram {
    pub fn prove(&self, source_frames: &[Vec<Vec<u64>>]) -> Result<RawWordProof> {
        let frames = self.stock.project_frames(source_frames)?;
        let words = self.primary.pack(&frames)?;
        let live = words.len();
        let statement = self.stock.statement();
        let legacy_key = self.stock.verifier();
        let shape = match Shape::new(legacy_key, statement, &self.local_header) {
            std::ops::ControlFlow::Continue(shape) => shape,
            std::ops::ControlFlow::Break(message) => return Err(failed(message)),
        };
        let native_shape = match Shape::new(&self.native_key, statement, &self.local_header) {
            std::ops::ControlFlow::Continue(shape) => shape,
            std::ops::ControlFlow::Break(message) => return Err(failed(message)),
        };
        let lane_words = 1usize << (shape.stack - leanvm_verifier::INITIAL_FOLDING_FACTOR);
        let written = live.max(1).next_multiple_of(lane_words);
        let mut stack = Vec::with_capacity(written);
        stack.extend(words.into_iter().map(F64));
        stack.resize(written, F64::ZERO);
        let rate = statement.log_inv_rate as usize;
        let (commitment, committed) = pcs::whir::commit(&stack, shape.stack, rate);
        let mut transcript = ProverState::new(self.id.words(), self.public_digest.words());
        transcript.add_root(&commitment.root);
        let ood = pcs::ood::ood_sample(&mut transcript, &stack, shape.stack);

        // This transposed pack is ONLY local preprocessing for the old mixed
        // arithmetic kernels. Its bytes are never committed or opened.
        let (compute_header, transposed) =
            pack::pack_frames(legacy_key.program(), &frames, vec![])?;
        let compute_shape = match Shape::new(legacy_key, statement, &compute_header) {
            std::ops::ControlFlow::Continue(shape) => shape,
            std::ops::ControlFlow::Break(message) => return Err(failed(message)),
        };
        let parts = tables::scatter(&compute_shape, &transposed);
        drop(transposed);
        let (ops, y, z0, endpoints) = layer::prove(&mut transcript, &shape, &parts, None);
        if endpoints.is_some() {
            return Err(failed("raw-word accelerator ABI is not implemented"));
        }
        let y = native_point(&y);
        let z0 = native_point(&z0);
        let eqy = eq_table(&y);
        let map = tables::InstanceProjection::new(&y);
        let mut native_columns = Vec::with_capacity(parts.len());
        let mut boolean_columns = Vec::with_capacity(parts.len());
        let counts: Vec<_> = parts.iter().map(|part| part.n).collect();
        for (component, part) in parts.iter().enumerate() {
            if part.n == 0 {
                native_columns.push(vec![]);
                boolean_columns.push(vec![]);
                continue;
            }
            let mut columns = part.projections(&eqy, &map, part.input.len());
            let prefix = self.boolean_words[component] as usize;
            let width = self.stock.source().components[component].witness_words as usize;
            let virtual_width = 64 * prefix + width - prefix;
            if columns.len() < virtual_width {
                return Err(failed("legacy preprocessing omitted a raw source column"));
            }
            let native = (0..width)
                .map(|word| {
                    if word < prefix {
                        (0..64)
                            .map(|bit| columns[64 * word + bit].mul_base(F64(1u64 << bit)))
                            .sum()
                    } else {
                        columns[64 * prefix + word - prefix]
                    }
                })
                .collect();
            native_columns.push(native);
            // The Boolean source view is zero on the native-only suffix,
            // even though the legacy mixed virtual input has values there.
            columns.truncate(64 * prefix);
            boolean_columns.push(columns);
        }
        drop(parts);
        drop(frames);

        let native_ops = Self::operands(&ops, false);
        let native_point = open::universal_projected(
            &mut transcript,
            &native_shape,
            &native_columns,
            &counts,
            &native_ops,
            &y,
            &z0,
            &eqy,
        );
        let width = usize::from(self.local_header.word_bits);
        let pieces = self
            .pieces(&native_point, false)?
            .into_iter()
            .map(piece)
            .collect();
        let values = stack[..live].iter().copied().map(F128::from).collect();
        let (mut native_terminal, native_value) =
            tiles::product::word_product(&mut transcript, width, pieces, values);
        transcript.add_scalar(native_value);
        native_terminal.resize(shape.stack, F128::ZERO);
        let native_claim = StackClaim::Point {
            offset: 0,
            low_point: native_terminal.clone(),
            value: native_value,
        };

        let ring = if self.has_boolean {
            let boolean_ops = Self::operands(&ops, true);
            let point = open::universal_projected(
                &mut transcript,
                &shape,
                &boolean_columns,
                &counts,
                &boolean_ops,
                &y,
                &z0,
                &eqy,
            );
            let pieces = self.pieces(&point, true)?.into_iter().map(piece).collect();
            // Six low coordinates now mean bits WITHIN each raw word.
            // The earlier Rs64 normalization used six INSTANCE coordinates.
            let claim = tiles::bits::<1, 8>(&mut transcript, &stack[..live], width, pieces);
            Some(RingSwitchOpen {
                offset: 0,
                claims: vec![claim],
            })
        } else {
            None
        };
        let config = leanvm_verifier::derive_config(shape.stack, rate)
            .map_err(|_| failed("raw word WHIR configuration"))?;
        if let Some(ring) = ring {
            pcs::stack_open::open_batch_mixed_whir_stacked(
                &mut transcript,
                shape.stack,
                stack,
                committed,
                &config,
                &[native_claim, ood],
                &ring,
            );
        } else {
            // One ordinary point plus OOD: no Phi map sampling and no slices.
            pcs::stack_open::open_factored_whir_stacked(
                &mut transcript,
                shape.stack,
                stack,
                committed,
                &config,
                &[ScaledPointWeight {
                    point: native_terminal,
                    scale: F128::ONE,
                }],
                &[],
                native_value,
                &ood,
            );
        }
        let mut bytes = transcript.into_proof();
        bytes.push(
            u8::try_from(written / lane_words).map_err(|_| failed("raw word L0 lane count"))?,
        );
        Ok(RawWordProof { bytes })
    }
}
