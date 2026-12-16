//! Concrete EVM circuits. The former AbstractPermCS predicates are specifications.
//! Only explicit circuit netlists are accepted by this module.
pub mod admitted_message;
pub mod blake2;
pub mod blake2_driver;
pub mod circuit;
pub mod copy;
pub mod division_buckets;
pub mod exponentiation;
pub mod hash;
pub mod hash_precompiles;
pub mod hash_slices;
pub mod hash_words;
pub mod integers;
mod integer_products;
pub mod modular_integers;
pub mod node_hash;
pub mod ripemd;
pub mod root_auxiliary;
pub mod root_public;
pub mod trie_branch_pair;
pub mod trie_accounts;
pub mod trie_keys;
pub mod trie_leaf;
pub mod trie_nodes;
pub mod trie_shared;
pub mod trie_storage;
mod trie_traversal;
pub mod validate;
