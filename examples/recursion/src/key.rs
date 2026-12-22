use rcs::{dsl::build::Program, programs::aggregate::AggregateProgram};

pub fn build() -> rcs::Result<AggregateProgram> {
    let built = program::Target::build();
    built
        .install_extraction(&affine_kernels::extract().expect("affine extraction"))
        .expect("generated kernels match program");
    AggregateProgram::new(built.lower_sparse(Default::default())?)
}
