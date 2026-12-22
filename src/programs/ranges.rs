//! Tuple domains shared by the affine partition walk and the recursive verifier.
// The generated application checks these against its component registry at
// compile time. The native verifier refers to these indices before codegen.
pub const SHORT_HASH: usize = 7;
pub const PERM: usize = 8;
pub const FIRST_NATIVE: usize = 15;

pub const CURSOR: u64 = u64::from_le_bytes(*b"RCSspan1");
pub const CHILD_INPUT: u64 = u64::from_le_bytes(*b"RCSchld1");
pub const WALK: u64 = u64::from_le_bytes(*b"RCSrows1");
pub const WORD: u64 = u64::from_le_bytes(*b"RCShword");
pub const HASH: u64 = u64::from_le_bytes(*b"RCShhash");
pub const BOUNDARY: u64 = u64::from_le_bytes(*b"RCSbound");
pub const ROWS: u64 = 4 << 48;
pub const ROW_STRIDE: u64 = 1 << 16;
