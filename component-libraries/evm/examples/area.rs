//! Print the allocated DSL layout of every block circuit path, without
//! compiling generated witnesses or constructing the proving key.
use evm::block::Target;
use rcs::dsl::build::Program;
use std::io::{self, Write};

fn main() -> io::Result<()> {
    let program = Target::build();
    let mut csv = io::BufWriter::new(io::stdout().lock());
    writeln!(
        csv,
        "id,component,choices,boolean_bits,field_bits,witness_bits,frame_words,tuples,tuple_bits,tuple_words"
    )?;
    for (id, c) in program.components.iter().enumerate() {
        let name = program.component_symbol(id);
        let choices: String = c
            .decisions()
            .iter()
            .map(|d| if d.taken { 'T' } else { 'F' })
            .collect();
        let mut tuples = 0;
        let mut bits = 0;
        let mut words = 0;
        for tuple in c.permutation.iter().flat_map(|side| &side.tuples) {
            let width: usize = tuple.iter().map(|part| part.expression.bits()).sum();
            tuples += 1;
            bits += width;
            words += width.div_ceil(64);
        }
        writeln!(
            csv,
            "{id},{name},{choices},{},{},{},{},{tuples},{bits},{words}",
            c.boolean.layout.bits,
            c.field.layout.bits,
            c.witness.bits,
            c.frame_words()
        )?;
    }
    csv.flush()
}
