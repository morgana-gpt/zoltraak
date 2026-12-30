//! All protocol discriminants live here. Lanes are concatenated low bits
//! first. A channel has one fixed layout, independent of its producer.
use crate::Wire;
use rcs::dsl::build::{Builder, Config, helpers, primitives::*, scoped};

#[derive(Clone, Copy)]
#[repr(u8)]
pub(crate) enum Channel {
    Call = 1,          // dispatch ID, arguments including hot transfers, results
    Reply = 2,         // ticket, final step, payload
    Parent = 3,        // child birth, remaining hot lanes, output window and kind
    FrameAccount,      // frame birth, last access, account
    Scratch,           // transaction, dense address, last access, word
    ScratchBoundary,   // transaction, final clock, ordered address cursor
    Code,              // image, index, last access, immutable word
    Slot,              // domain, account, slot, last access, word
    TransientBoundary, // transaction, final clock, ordered key cursor
    Journal,           // transaction, last access, latest live write
    Undo,              // write timestamp, predecessor, key, old value
    Rewind,            // transaction, frame mark, clock, next write
    Release,           // transaction, next committed write, settlement step
    Copy,              // time, parent depth, births, source, destination, remaining bytes
    Executable,        // image, slot, time, digest or word, byte length or JUMPDEST mask
    IndexedLeaf,       // block trie, RLP key index, path start, child reference, byte length
    Block,             // header commitments consumed by the completed execution
    Instruction,       // image, byte PC, time, non-PUSH opcode
    Immediate,         // image, byte PC, time, PUSH1..32 opcode, stack value
    InputView,         // frame birth, last access, parent RAM handle and byte range
    OutputView,        // frame birth, last access, returned RAM handle and byte range
    Environment,       // transaction owner or zero, tagged index, last access, immutable word
    FrameCaller,       // frame birth, last access, caller
    FrameValue,        // frame birth, last access, call value
}

impl Channel {
    pub(crate) fn tag(self, b: &mut Builder<impl Config>) -> Wire {
        b.constant(8, &[self as u64])
    }

    pub(crate) fn send(self, b: &mut Builder<impl Config>, lanes: &[Wire]) {
        let tag = self.tag(b);
        b.left(&[&[tag][..], lanes].concat());
    }

    pub(crate) fn receive(self, b: &mut Builder<impl Config>, lanes: &[Wire]) {
        let tag = self.tag(b);
        b.right(&[&[tag][..], lanes].concat());
    }
}

pub(crate) fn equal(b: &mut Builder<impl Config>, a: Wire, expected: Wire) {
    b.assert_and(a, a, expected);
}

pub(crate) fn require(b: &mut Builder<impl Config>, flag: Wire) {
    let one = b.constant(1, &[1]);
    equal(b, flag, one);
}

pub(crate) fn zero(b: &mut Builder<impl Config>, bits: usize) -> Wire {
    b.constant(bits, &vec![0; bits.div_ceil(64)])
}

#[scoped]
pub(crate) fn before(b: &mut Builder, old: Wire, now: Wire) {
    let (_, less) = helpers::overflowing_sub(b, old, now);
    require(b, less);
}

pub(crate) fn at_most(b: &mut Builder<impl Config>, a: Wire, limit: Wire) {
    helpers::checked_sub(b, limit, a);
}

pub(crate) fn bump(b: &mut Builder<impl Config>, x: Wire) -> Wire {
    let one = b.constant(x.bits(), &[1]);
    helpers::checked_add(b, x, one)
}

pub(crate) fn join_words(b: &mut Builder<impl Config>, words: &[Wire]) -> Wire {
    words
        .iter()
        .copied()
        .reduce(|a, d| b.apply(join, (a, d)))
        .unwrap()
}

pub(crate) fn width(value: Wire, bits: usize) -> Wire {
    assert_eq!(value.bits(), bits, "invalid EVM lane width");
    value
}
