/// Split a run where either the source or destination crosses a limb.
pub(super) fn chunks(
    mut src: usize,
    mut dst: usize,
    mut len: usize,
    mut visit: impl FnMut(usize, usize, u64),
) {
    while len > 0 {
        let count = len.min(64 - src % 64).min(64 - dst % 64);
        visit(src, dst, u64::MAX >> (64 - count));
        src += count;
        dst += count;
        len -= count;
    }
}
