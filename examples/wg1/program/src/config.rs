use rcs::dsl::build::Config;

pub struct ProgramConfig {
    pub(crate) call_perm_id: usize,
}

impl Config for ProgramConfig {
    const COMPONENT_ID_N: usize = 4;
    const FIELD_BITS: usize = 128;
}
