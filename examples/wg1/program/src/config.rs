use rcs::dsl::build::Config;

pub struct ProgramConfig;

impl Config for ProgramConfig {
    type Metadata = ();
    const COMPONENT_ID_BITS: usize = 16;
    const FIELD_BITS: usize = 128;
}
