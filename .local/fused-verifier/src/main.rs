fn main() { let _ = rcs::word_chiplets::protocol::WordProgram::new(vec![],vec![]).map(|p|p.with_fused_frontier_secondary().verify(&[])); }
