//! Contracts for loading and reading executable images. The existing
//! [`crate::Catalog`] and [`crate::Rom`] support preloaded raw words only.
use crate::Wire;

/// Each handle builds one immutable image. The caller authenticates the source
/// bytes and length, for example against an account's code hash or a RAM slice.
/// Implementations should consider [`crate::WriteOnceRom`] for storage.
///
/// ```
/// use evm::CodeLoader;
/// use rcs::dsl::build::AffineUN as Wire;
///
/// fn load_one_word(loader: &mut impl CodeLoader, word: Wire, len: Wire) -> Wire {
///     let mut image = loader.new_image();
///     loader.append_word(&mut image, word);
///     loader.seal_image(image, len)
/// }
/// ```
pub trait CodeLoader {
    /// State for an unfinished image. A loader spanning several components
    /// must authenticate this state at each handoff.
    type Pending;

    fn new_image(&mut self) -> Self::Pending;

    /// Append the next 32 bytes in code order, first byte in the low 8 bits.
    fn append_word(&mut self, image: &mut Self::Pending, word: Wire);

    /// Publish a fresh nonzero 32-bit ID. Require exactly ceil(byte_len / 32)
    /// words and zero unused bytes in the last word. A zero-length image has
    /// no words. The 32-bit byte length excludes any implicit STOPs.
    fn seal_image(&mut self, image: Self::Pending, byte_len: Wire) -> Wire;
}

/// All reads must refer to an image sealed before this access. Image IDs,
/// byte offsets and lengths are 32 bits. Only the account binding rolls back.
pub trait CodeReader {
    fn code_len(&mut self, image: Wire) -> Wire;

    /// Authenticated 8-bit byte, zero beyond the logical end of the image.
    fn code_byte(&mut self, image: Wire, offset: Wire) -> Wire;

    /// One iff the given offset is a JUMPDEST instruction in the image.
    /// A 0x5b inside PUSH data or an offset beyond the end returns zero.
    fn is_jumpdest(&mut self, image: Wire, offset: Wire) -> Wire;
}
