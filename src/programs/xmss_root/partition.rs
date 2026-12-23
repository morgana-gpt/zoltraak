//! Each public tuple identifies one child and one row of its statement.
//! The very same words feed its permutation boundary and transcript.
use super::field::{Assembly, Builder, Definition, Expr, Kernel, port, wires};
use crate::{
    E,
    description::WordSource::Constant as C,
    programs::ranges::{BOUNDARY, HASH, ROW_STRIDE, ROWS, WORD},
};

pub(super) const PERM: usize = 0;
const ROW: usize = 1;
const ABSORB: usize = 2;
pub(super) const BASE: usize = ABSORB + 1;
pub(super) const OUTPUT: u64 = u64::from_le_bytes(*b"RCSout01");
pub(super) const INPUT: u64 = u64::from_le_bytes(*b"XMSSrow1");

fn row() -> Definition {
    let mut b = Builder::new(10, 0);
    let w = wires(0, 10);
    b.right.push(port(INPUT, &[&w]));
    b.left.push(port(BOUNDARY, &[&w[..1], &[C(2)], &w[1..]]));
    let next = b.increment(&w[1]);
    let shift = ROW_STRIDE.trailing_zeros() as usize;
    let mut prev = b.shifted(&w[1], shift, ROWS);
    let data = [C(10), C(0), C(super::ENTRY.into())]
        .into_iter()
        .chain(w[2..].iter().cloned());
    for (i, value) in data.enumerate() {
        let dest = if i == 10 {
            b.shifted(&next, shift, ROWS)
        } else {
            b.shifted(&w[1], shift, ROWS | (i + 1) as u64)
        };
        b.left
            .push(port(WORD, &[&w[..1], &[prev, dest.clone(), value]]));
        prev = dest;
    }
    b.finish(None, vec![])
}

fn block(last: bool) -> Definition {
    let mut b = Builder::new(61, 25);
    let w = wires(0, 61);
    let mut state = w[1..26].to_vec();
    let pos = &w[26..44];
    b.right
        .push(port(HASH, &[&w[..1], &[C(0), pos[0].clone()], &state]));
    for (i, word) in w[44..].iter().enumerate() {
        b.right.push(port(
            WORD,
            &[&w[..1], &pos[i..i + 2], std::slice::from_ref(word)],
        ));
        let mut v = Expr::word(&state[i]).add(&Expr::word(word));
        if last && i == 16 {
            v = v.add(&Expr::lit(E::new(1 << 63, 0)));
        }
        state[i] = b.base(v);
    }
    let output = b.permute(state);
    let published = if last { &output[..4] } else { &output };
    b.left.push(port(
        HASH,
        &[&w[..1], &[C(last as u64), pos[17].clone()], published],
    ));
    b.finish(None, output)
}

#[cfg_attr(not(feature = "prover"), allow(dead_code))]
pub(super) struct PublicRows {
    row: Kernel,
    blocks: [Kernel; 2],
}
impl PublicRows {
    pub fn build(p: &mut Assembly) -> Self {
        assert_eq!(p.len(), ROW);
        Self {
            row: p.add("partition.row", row()),
            blocks: [false, true].map(|last| {
                p.add(
                    if last {
                        "partition.last_block"
                    } else {
                        "partition.block"
                    },
                    block(last),
                )
            }),
        }
    }
    #[cfg(feature = "prover")]
    pub fn frames(
        &self,
        out: &mut [Vec<Vec<u64>>],
        id: usize,
        cells: &[Vec<u64>],
        blocks: &[[u64; 35]],
    ) -> crate::Result<()> {
        for (i, cell) in cells.iter().enumerate() {
            let args = [&[id as u64, i as u64][..], &cell[2..]].concat();
            let (frame, _) = self.row.run(&args, &[], |_, _| unreachable!())?;
            frame.emit(ROW, out);
        }
        let mut state = vec![0; 25];
        for (i, block) in blocks.iter().enumerate() {
            let last = usize::from(i + 1 == blocks.len());
            let args = [&[id as u64][..], &state, block].concat();
            let (frame, next) = self.blocks[last].run(&args, &[], |id, input| {
                super::permutation_frame(out, id, input)
            })?;
            frame.emit(ABSORB + last, out);
            state = next;
        }
        Ok(())
    }
}
