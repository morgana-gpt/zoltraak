//! Static sizes of one instance of each component and call counts for a run.
use super::{Protocol, shape::ensure};
use crate::{
    Error, Result,
    dsl::build::vspark::{IMAGES, ProgramMatrices, export::Stats as VsparkStats},
    vspark::Matrix,
};
use std::fmt::{self, Display, Formatter};

#[cfg(feature = "prover")]
mod channels;
#[cfg(feature = "prover")]
pub use channels::ChannelStats;
#[cfg(feature = "prover")]
pub(super) use channels::{ChannelSummary, count as count_channels};

/// Fixed work for the entire program, including custom ports. No execution
/// counts enter these statistics. Support sizes include the affine selector.
#[cfg(feature = "prover")]
#[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Serialize)]
pub struct LinearLayerStats {
    pub component_bits: usize,
    pub input_bits: u8,
    pub output_bits: u8,
    pub support_rows: usize,
    pub support_columns: usize,
    /// Nonzero coefficients after cancellations, expanding shared ranges.
    pub nonzeros: usize,
    /// Single unit and non-unit coefficients outside the packed ranges.
    pub copies: usize,
    pub weighted: usize,
    /// Bit positions scaled once per range, even if shared by many rows.
    pub packed_columns: usize,
    /// Row contributions to those ranges, including split ranges.
    pub packed_rows: usize,
    /// Ordinary evaluation used for an accumulated claim.
    pub point: crate::vspark::OpeningStats,
    /// Expression evaluated for a fresh proof after preparing the inputs.
    pub fresh: crate::vspark::OpeningStats,
}

/// Sizes count the live prefix, including internal holes. Each A/B/C triple
/// contributes one Boolean bit or one extension-field element.
#[derive(Clone, Debug, Default, PartialEq, Eq, serde::Serialize)]
#[cfg_attr(feature = "generated-vspark", derive(serde::Deserialize))]
pub struct ComponentStats {
    pub name: &'static str,
    pub witness_bits: usize,
    /// Combined width of all send and receive tuples, including calls.
    pub io_bits: usize,
    pub boolean_targets: usize,
    pub field_targets: usize,
    /// One op per binary coordinate, basis multiplier or child placement.
    pub vspark_ops: usize,
}

#[derive(Clone, Debug, PartialEq, Eq, serde::Serialize)]
#[cfg_attr(feature = "generated-vspark", derive(serde::Deserialize))]
#[cfg_attr(
    feature = "generated-vspark",
    serde(bound(deserialize = "'de: 'static"))
)]
pub struct ProgramStats {
    /// Component ID is the index in this list.
    pub components: Vec<ComponentStats>,
    /// Each size is summed once per component. V-SPARK counts definitions
    /// shared by several components only once in the program total.
    pub total: ComponentStats,
    /// Static representation of the key's maps, including fixed custom ports.
    pub vspark: VsparkStats,
}

/// Serializable program-wide metrics in the same component order as the
/// execution counts. Shared V-SPARK definitions count once in the totals.
#[cfg(feature = "prover")]
#[derive(serde::Serialize)]
pub struct ProgramReport<'a> {
    pub total: &'a ComponentStats,
    pub vspark_bytes: usize,
    pub vspark_dictionary_bytes: usize,
    pub vspark_depth: usize,
    pub linear_layer: LinearLayerStats,
    pub components: &'a [ComponentStats],
    pub layout: &'a [super::Component],
    pub channels: Vec<ChannelStats>,
    /// Widths of the individual sends and receives before word rounding.
    pub tuple_bits: Vec<[&'a [usize]; 2]>,
}

impl ProgramStats {
    pub(super) fn new(mut components: Vec<ComponentStats>, maps: &ProgramMatrices) -> Self {
        let d = &maps.dictionary;
        let mut total = ComponentStats {
            name: "total",
            ..Default::default()
        };
        let mut seen = vec![None; d.entries().len()];
        let mut stack = Vec::new();
        for (i, c) in components.iter_mut().enumerate() {
            let m = &maps.components[i];
            if let Some(kind) = m.custom {
                c.witness_bits = kind.committed_bits();
                c.io_bits = d.get(m.right.matrix()).dimensions().0;
            }
            total.witness_bits += c.witness_bits;
            total.io_bits += c.io_bits;
            total.boolean_targets += c.boolean_targets;
            total.field_targets += c.field_targets;

            // Visit the DAG once per component, even when a block is placed
            // repeatedly or shared by different channels. Never expand it.
            stack.extend(IMAGES.map(|image| m.map(image).matrix()));
            while let Some(id) = stack.pop() {
                let previous = seen[d.index(id)].replace(i);
                if previous == Some(i) {
                    continue;
                }
                let ops = match d.get(id) {
                    Matrix::Binary { entries, .. } => entries.len(),
                    Matrix::MulPower(_) => 1,
                    Matrix::Sum { terms, .. } => {
                        stack.extend(terms.iter().map(|t| t.matrix));
                        terms.len()
                    }
                };
                c.vspark_ops += ops;
                if previous.is_none() {
                    total.vspark_ops += ops;
                }
            }
        }
        Self {
            components,
            total,
            vspark: maps.stats(),
        }
    }
}

/// Calls in component ID order, including components with zero calls.
pub struct ExecutionStats<'a> {
    components: &'a [ComponentStats],
    pub counts: &'a [u32],
}

impl ExecutionStats<'_> {
    /// Component ID, symbol and number of calls, in registry order.
    pub fn calls(&self) -> impl ExactSizeIterator<Item = (usize, &'static str, u32)> + '_ {
        self.components
            .iter()
            .zip(self.counts)
            .enumerate()
            .map(|(id, (component, &count))| (id, component.name, count))
    }
}

impl Protocol {
    /// Add the generated writer's tuple widths to the compiled key statistics.
    /// A fixed relation has one receive tuple supplied by the protocol itself.
    #[cfg(feature = "prover")]
    pub fn program_report<'a>(
        &'a self,
        writer_tuples: &'a [[&'a [usize]; 2]],
    ) -> Result<ProgramReport<'a>> {
        let stats = self.program_stats()?;
        let layout = &self.program().components;
        ensure(
            writer_tuples.len() == layout.len(),
            "writer component count",
        )?;
        let mut tuple_bits = writer_tuples.to_vec();
        for (id, _) in self.program().custom_ports() {
            tuple_bits[id] = [&[], std::slice::from_ref(&stats.components[id].io_bits)];
        }
        Ok(ProgramReport {
            total: &stats.total,
            vspark_bytes: stats.vspark.total_bytes,
            vspark_dictionary_bytes: stats.vspark.dictionary_bytes,
            vspark_depth: stats.vspark.depth,
            linear_layer: self
                .matrix()
                .linear_layer_stats()
                .ok_or_else(|| Error::Description("missing compiled V-SPARK statistics".into()))?,
            components: &stats.components,
            layout,
            channels: self.channel_stats()?,
            tuple_bits,
        })
    }

    /// Exact DSL sizes are unavailable from a bare list of sparse entries.
    pub fn program_stats(&self) -> Result<&ProgramStats> {
        self.matrix()
            .program_stats()
            .ok_or_else(|| Error::Description("this key has no component layout statistics".into()))
    }

    /// Pass the component counts from the statement or a fixed root proof.
    pub fn execution_stats<'a>(&'a self, counts: &'a [u32]) -> Result<ExecutionStats<'a>> {
        let components = &self.program_stats()?.components;
        ensure(
            counts.len() == components.len(),
            "execution component counts",
        )?;
        Ok(ExecutionStats { components, counts })
    }
}

impl Display for ProgramStats {
    fn fmt(&self, f: &mut Formatter<'_>) -> fmt::Result {
        writeln!(
            f,
            "id\tcomponent\twitness_bits\tio_bits\tboolean_targets\tfield_targets\tvspark_ops"
        )?;
        let mut row = |id: &dyn Display, c: &ComponentStats| {
            writeln!(
                f,
                "{id}\t{}\t{}\t{}\t{}\t{}\t{}",
                c.name, c.witness_bits, c.io_bits, c.boolean_targets, c.field_targets, c.vspark_ops
            )
        };
        for (i, c) in self.components.iter().enumerate() {
            row(&i, c)?;
        }
        row(&"-", &self.total)
    }
}

impl Display for ExecutionStats<'_> {
    fn fmt(&self, f: &mut Formatter<'_>) -> fmt::Result {
        writeln!(f, "id\tcomponent\tcalls")?;
        for (i, name, count) in self.calls() {
            writeln!(f, "{i}\t{name}\t{count}")?;
        }
        Ok(())
    }
}
