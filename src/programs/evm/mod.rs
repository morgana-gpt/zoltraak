//! Concrete EVM circuits. The former AbstractPermCS predicates are specifications.
//! Only explicit circuit netlists are accepted by this module.
pub mod circuit;
pub mod blake2;
pub mod blake2_driver;
pub mod copy;
pub mod hash;
pub mod hash_slices;
pub mod hash_precompiles;
pub mod hash_words;
pub mod ripemd;
pub mod integers;
pub mod validate;
