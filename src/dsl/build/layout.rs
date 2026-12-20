//! Locations are logical until the component is finalized.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Location {
    pub n: usize,
    pub index: usize,
}

pub(super) fn width(n: usize) -> usize {
    assert!(n < usize::BITS as usize, "width exponent overflow");
    1usize << n
}

#[derive(Default, Debug)]
pub struct Layout {
    counts: Vec<usize>,
    bases: Vec<usize>,
    pub bits: usize,
    pub stride_words: usize,
}
impl Layout {
    pub(super) fn allocate(&mut self, n: usize) -> Location {
        width(n);
        if self.counts.len() <= n {
            self.counts.resize(n + 1, 0)
        }
        let index = self.counts[n];
        self.counts[n] += 1;
        Location { n, index }
    }
    pub(super) fn finish(&mut self) {
        self.bases.resize(self.counts.len(), 0);
        let mut bits = 0usize;
        for (n, &count) in self.counts.iter().enumerate().rev() {
            self.bases[n] = bits;
            bits = bits
                .checked_add(count.checked_mul(width(n)).expect("bucket size overflow"))
                .expect("layout overflow");
        }
        self.bits = bits;
        self.stride_words = bits.div_ceil(64);
    }
    pub fn offset(&self, loc: Location) -> usize {
        assert!(loc.index < self.counts[loc.n]);
        self.bases[loc.n] + loc.index * width(loc.n)
    }
    pub fn read(&self, words: &[u64], loc: Location) -> Vec<u64> {
        let offset = self.offset(loc);
        let size = width(loc.n);
        if size < 64 {
            vec![(words[offset / 64] >> (offset % 64)) & ((1 << size) - 1)]
        } else {
            words[offset / 64..offset / 64 + size / 64].to_vec()
        }
    }
    pub(super) fn write(&self, words: &mut [u64], loc: Location, value: &[u64]) {
        check(loc.n, value);
        let offset = self.offset(loc);
        if loc.n < 6 {
            let mask = ((1u64 << width(loc.n)) - 1) << (offset % 64);
            let word = &mut words[offset / 64];
            *word = (*word & !mask) | (value[0] << (offset % 64));
        } else {
            words[offset / 64..offset / 64 + value.len()].copy_from_slice(value)
        }
    }
}

pub(super) fn check(n: usize, v: &[u64]) {
    assert_eq!(v.len(), width(n).div_ceil(64), "wrong limb count");
    assert!(n >= 6 || v[0] >> width(n) == 0, "nonzero padding");
}
