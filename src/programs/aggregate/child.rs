//! A child uses addresses starting at zero in its own proof. This walk reads
//! the parent's public rows once and supplies exactly that translated sequence
//! to the child verifier. The same public fields supply both inherited records.
#[cfg(feature = "prover")]
use super::field::Kernel;
use super::field::{Assembly, Definition};
use super::{
    field::{Builder, wires},
    fold, partition,
};
use crate::{description::WordSource, verifier::accumulation::FOLD_RECORD};
use WordSource::Constant as C;
const START: usize = fold::END;
pub(super) const END: usize = START + 1;
use crate::programs::ranges::WALK;
pub(super) const PUBLIC: u64 = u64::from_le_bytes(*b"RCSpubl1");
fn port(tag: u64, args: Vec<WordSource>) -> Vec<WordSource> {
    [vec![C(tag)], args].concat()
}
fn start(layout: fold::Layout) -> Definition {
    let mut b = Builder::new(7, 0);
    let w = wires(0, 7); // first,end,ordinal,key
    b.right.push(port(partition::CHILD_INPUT, w.clone()));
    b.left.push(port(
        super::sponge::START,
        [vec![w[2].clone()], w[3..].to_vec()].concat(),
    ));
    for step in 0..13 {
        b.left
            .push(port(super::keccak::RUN, vec![w[2].clone(), C(step)]));
    }
    let data = b.advice(1 + 2 * (layout.tensor() + 1 + 22 + 1));
    let n = &data[0];
    b.check_sum(&w[0], n, &w[1]);
    b.left
        .push(port(WALK, vec![w[2].clone(), C(0), w[0].clone()]));
    b.right
        .push(port(WALK, vec![w[2].clone(), n.clone(), w[1].clone()]));
    let (t, k) = data[1..].split_at(2 * (layout.tensor() + 1));
    for (index, p) in [(0, t), (2, k)] {
        let digest = b.hash(
            &[
                vec![C(FOLD_RECORD), C(index), C(p.len() as u64 / 2)],
                p.to_vec(),
            ]
            .concat(),
        );
        b.left.push(port(
            fold::RECORD,
            [vec![w[2].clone(), C(index)], digest].concat(),
        ));
    }
    b.left.push(port(
        PUBLIC,
        [
            vec![w[2].clone(), n.clone()],
            w[3..].to_vec(),
            data[1..].to_vec(),
        ]
        .concat(),
    ));
    b.finish(None, vec![])
}
pub(super) struct Intake {
    #[cfg(feature = "prover")]
    start: Kernel,
}
impl Intake {
    pub fn build(p: &mut Assembly, l: fold::Layout) -> Self {
        assert_eq!(p.len(), START);

        let start = p.add("child.start", start(l));

        #[cfg(not(feature = "prover"))]
        let _ = start;
        Self {
            #[cfg(feature = "prover")]
            start,
        }
    }
    #[cfg(feature = "prover")]
    pub fn frames(
        &self,
        out: &mut [Vec<Vec<u64>>],
        range: std::ops::Range<usize>,
        ordinal: usize,
        node: &super::NodeProof,
    ) -> crate::Result<()> {
        let st = &node.statement;
        let args = [
            &[range.start as u64, range.end as u64, ordinal as u64][..],
            &st.left[0][3..7],
        ]
        .concat();
        let data = [&[range.len() as u64][..], &st.left[0][7..]].concat();
        let (f, _) = self.start.run(&args, &data, |id, args| {
            super::permutation_frame(out, id, args)
        })?;
        f.emit(START, out);
        Ok(())
    }
}
