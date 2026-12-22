//! The entry and empty fold use the dynamic tensor dimension of the linked key.
//! All range checks and row addressing are in the affine application.
use super::field::{Assembly, Builder, port, wires};
#[cfg(feature = "prover")]
use super::{Result, field};
use crate::description::WordSource::Constant as C;
pub(super) use crate::programs::ranges::{CHILD_INPUT, CURSOR, FIRST_NATIVE as ROOT, PERM};
pub(super) const BASE: usize = ROOT + 1;
pub(super) const OUTPUT: u64 = u64::from_le_bytes(*b"RCSout01");

pub(super) struct Partition {
    #[cfg(feature = "prover")]
    root: field::Kernel,
    #[cfg(feature = "prover")]
    base: field::Kernel,
}

pub(super) fn build(source: &mut Assembly, public: &[u64]) -> Partition {
    assert_eq!(source.len(), ROOT);
    let mut b = Builder::new(public.len(), 0);
    let w = wires(0, public.len());
    let total = b.advice(1);
    b.left
        .push(port(CURSOR, &[&w[..1], &[C(0), C(0)], &total, &w[1..5]]));
    b.left.push(port(OUTPUT, &[&total, &w[1..]]));
    // Every child has both native words and Boolean tiles, even on a direct leaf.
    let mut entry = b.finish(Some(ROOT), vec![]);
    entry.body = entry.body.word_frame();
    let root = source.add(entry);

    let mut b = Builder::new(4, 0);
    let neutral = public[5..].iter().copied().map(C).collect::<Vec<_>>();
    b.right
        .push(port(OUTPUT, &[&[C(0)], &wires(0, 4), &neutral]));
    let base = source.add(b.finish(None, vec![]));
    #[cfg(not(feature = "prover"))]
    let _ = (root, base);
    Partition {
        #[cfg(feature = "prover")]
        root,
        #[cfg(feature = "prover")]
        base,
    }
}

#[cfg(feature = "prover")]
impl Partition {
    pub fn begin(&self, out: &mut [Vec<Vec<u64>>], words: &[u64], total: u64) -> Result<()> {
        self.root
            .run(words, &[total], |_, _| unreachable!())?
            .0
            .emit(ROOT, out);
        if total == 0 {
            self.base
                .run(&words[1..5], &[], |_, _| unreachable!())?
                .0
                .emit(BASE, out);
        }
        Ok(())
    }
}
