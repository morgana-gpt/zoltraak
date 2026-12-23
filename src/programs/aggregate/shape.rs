//! The child shape is checked against the same metadata used by the program
//! tensor. A counter per component lets any number of tiles reuse its count.
#[cfg(feature = "prover")]
use super::field::Kernel;
use super::field::{Assembly, Definition};
use super::{
    field::{Builder, Expr, sum, table, wires},
    fold::Layout,
    header,
    tiling::{
        Y,
        address::{self, Width},
    },
};
use crate::{E, description::WordSource, verifier::Component as Metadata};
use WordSource::Constant as C;
const POP: usize = header::END;
const TILE: usize = POP + 1;
pub(super) const END: usize = TILE + 1;
const READ: u64 = u64::from_le_bytes(*b"RCSpread");
pub(super) const POPULATION: u64 = u64::from_le_bytes(*b"RCSpop02");
pub(super) const ADMISSIBLE: u64 = u64::from_le_bytes(*b"RCStile2");
fn port(tag: u64, body: &[WordSource]) -> Vec<WordSource> {
    [vec![C(tag)], body.to_vec()].concat()
}
fn number(bits: &[Expr]) -> Expr {
    bits.iter().enumerate().fold(Expr::default(), |s, (i, x)| {
        s.add(&x.clone().scale(E::new(1 << i, 0)))
    })
}
fn metadata_weight(eq: &[Expr], metadata: &[Metadata], f: impl Fn(&Metadata) -> u64) -> Expr {
    metadata.iter().zip(eq).fold(Expr::default(), |s, (c, x)| {
        s.add(&x.clone().scale(E::new(f(c), 0)))
    })
}
fn population(meta: &[Metadata]) -> Definition {
    let mut b = Builder::new(4, 0);
    let w = wires(0, 4); // child,component,count,y
    b.right.push(port(header::COUNT, &w));
    let eq = table(
        &mut b,
        &w[1],
        leanvm_verifier::multilinear::log2_ceil(meta.len() as u64),
    );
    b.zero(sum(&eq[meta.len()..]));
    let k = b.base(metadata_weight(&eq, meta, |c| u64::from(c.keccak)));
    let lr = (0..2)
        .map(|i| b.base(metadata_weight(&eq, meta, |c| u64::from(c.slots[i]))))
        .collect::<Vec<_>>();
    let y = table(&mut b, &w[3], 5);
    let cap = b.base(number(&y));
    let aux = b.advice(2); // slack to 2^y, number of tile references
    b.check_sum(&w[2], &aux[0], &cap);
    let lookup = |j| {
        port(
            READ,
            &[w[0].clone(), w[1].clone(), j, w[2].clone(), k.clone()],
        )
    };
    b.left.push(lookup(C(0)));
    b.right.push(lookup(aux[1].clone()));
    let payload = [w, lr].concat();
    b.left.push(port(POPULATION, &payload));
    b.left.push(port(super::gate::COUNTS, &payload));
    b.finish(None, vec![])
}
fn tile(layout: Layout) -> Definition {
    let x = layout.x;
    let mut b = Builder::new(9, 0);
    let w = wires(0, 9);
    b.right.push(port(header::DESCRIPTOR, &w));
    let aux = b.advice(8); // count, is Keccak, read#, source width, free, slack, Keccak end, slack
    let count = &aux[0];
    let is_k = Expr::word(&aux[1]);
    let next = b.increment(&aux[2]);
    let aeq = table(&mut b, &w[4], 5);
    let lookup = |i| {
        port(
            READ,
            &[w[0].clone(), w[2].clone(), i, count.clone(), aux[1].clone()],
        )
    };
    b.right.push(lookup(aux[2].clone()));
    b.left.push(lookup(next));
    let nb = b.bits(count, Y + 1);
    let beq = table(&mut b, &w[3], 5);
    let set = b.dot(&beq[..=Y], &nb);
    b.zero(set.plus_one());
    b.zero(sum(&aeq[x + 1..]));
    // Ordinary Boolean tiles must keep the six lane bits together.
    let subword = b.mul(is_k.clone().plus_one(), sum(&aeq[..6]));
    b.zero(subword);
    let offset = b.bits(&w[5], x);
    for (i, v) in offset.iter().enumerate() {
        let bad = b.mul(sum(&aeq[i + 1..]), v.clone());
        b.zero(bad);
    }
    b.check_sum(&w[7], &C(6), &aux[3]);
    b.check_sum(&w[3], &w[4], &aux[4]);
    b.check_sum(&aux[4], &aux[5], &aux[3]);
    let width = table(&mut b, &aux[3], 6);
    let free = table(&mut b, &aux[4], 6);
    let source = b.bits(&w[6], leanvm_verifier::MAX_STACKED_LOG + 6);
    for (i, v) in source.iter().enumerate() {
        // The set of forbidden bits is below free or at and above width.
        let forbidden = sum(&free[i + 1..]).add(&sum(&width[..=i]));
        let bad = b.mul(v.clone(), forbidden);
        b.zero(bad);
    }
    for v in &offset[13..] {
        let bad = b.mul(is_k.clone(), v.clone());
        b.zero(bad);
    }
    let gap = b.product([is_k.clone(), offset[11].clone(), offset[12].clone()]);
    b.zero(gap);
    let low = b.mul(is_k.clone(), number(&offset[..11]));
    let low = b.base(low);
    let extent = b.mul(is_k, number(&aeq));
    let extent = b.base(extent);
    b.check_sum(&low, &extent, &aux[6]);
    b.check_sum(&aux[6], &aux[7], &C(1600));
    // The instance dyadic block starts at the population with bits 0..=b cleared.
    let instances: Vec<_> = nb[..Y]
        .iter()
        .enumerate()
        .map(|(i, v)| b.mul(v.clone(), sum(&beq[..i])))
        .collect();
    let component = b.bits(&w[2], layout.z);
    let y = table(&mut b, &w[8], 5);
    let addresses = address::certify(
        &mut b,
        [&offset, &instances, &component, &source],
        [
            Width::Fixed(x),
            Width::Selected(&y),
            Width::Fixed(layout.z),
            Width::Selected(&width),
        ],
        [
            Width::Selected(&aeq),
            Width::Selected(&beq),
            Width::Fixed(0),
            Width::Selected(&free),
        ],
    );
    b.left.push(port(
        ADMISSIBLE,
        &[&w[..2], &aux[1..2], &w[3..5], &addresses].concat(),
    ));
    b.finish(None, vec![])
}
pub(super) struct Bounds {
    #[cfg(feature = "prover")]
    layout: Layout,
    #[cfg(feature = "prover")]
    population: Kernel,
    #[cfg(feature = "prover")]
    tile: Kernel,
}
impl Bounds {
    pub fn build(p: &mut Assembly, layout: Layout, meta: &[Metadata]) -> Self {
        assert_eq!(p.len(), POP);

        let population = p.add("shape.population", population(meta));
        let tile = p.add("shape.tile", tile(layout));
        #[cfg(not(feature = "prover"))]
        let _ = (population, tile);
        Self {
            #[cfg(feature = "prover")]
            layout,
            #[cfg(feature = "prover")]
            population,
            #[cfg(feature = "prover")]
            tile,
        }
    }
    #[cfg(feature = "prover")]
    pub fn frames(
        &self,
        out: &mut [Vec<Vec<u64>>],
        ordinal: usize,
        node: &super::NodeProof,
    ) -> crate::Result<()> {
        let id = ordinal as u64;
        let h = &node.header;
        let counts = &node.statement.counts;
        let mut refs = vec![0; counts.len()];
        for (i, t) in h.tiles.iter().enumerate() {
            let c = t.component as usize;
            let width = u64::from(h.word_bits) + 6;
            let free = u64::from(t.instance_bits) + u64::from(t.local.free_bits);
            let k = u64::from(c == crate::programs::ranges::PERM);
            let keccak_end = k * ((t.local.offset & 2047) + (1 << t.local.free_bits));
            let args = [
                id,
                i as u64,
                c as u64,
                t.instance_bits.into(),
                t.local.free_bits.into(),
                t.local.offset,
                t.source_offset,
                h.word_bits.into(),
                h.instance_bits.into(),
            ];
            let mut aux = vec![
                u64::from(counts[c]),
                k,
                refs[c],
                width,
                free,
                width - free,
                keccak_end,
                1600 - keccak_end,
            ];
            aux.extend(address::pack(self.layout, h, t, counts[c]));
            let (f, _) = self.tile.run(&args, &aux, |_, _| unreachable!())?;
            f.emit(TILE, out);
            refs[c] += 1;
        }
        for (i, &c) in counts.iter().enumerate() {
            let (f, _) = self.population.run(
                &[id, i as u64, c.into(), h.instance_bits.into()],
                &[(1 << h.instance_bits) - u64::from(c), refs[i]],
                |_, _| unreachable!(),
            )?;
            f.emit(POP, out);
        }
        Ok(())
    }
}
