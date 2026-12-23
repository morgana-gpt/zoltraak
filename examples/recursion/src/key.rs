use rcs::{dsl::build::Program, programs::aggregate::AggregateProgram};

pub fn build() -> rcs::Result<AggregateProgram> {
    let built = program::Target::build();
    built
        .install_extraction(&affine_kernels::extract().expect("affine extraction"))
        .expect("generated kernels match program");
    // The linked key also contains the word-based recursive components.
    // Their combined representation is the canonical entry list.
    AggregateProgram::new(
        built.lower_sparse(Default::default())?,
        rcs::verifier::NaiveMatrix::new,
    )
}
