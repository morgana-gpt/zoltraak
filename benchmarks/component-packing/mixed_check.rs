//! Standalone full-proof regression gate, compiled against the frozen rcs rlib.
use rcs::dsl::{Builder, Program as DslProgram, Word};
use rcs::description::Relation;
use rcs::verifier::{BooleanBackend, Profile, pack_frames};
use rcs::{Statement, Verifier};

fn accepts(key: &Verifier, statement: &Statement, frames: &[Vec<Vec<u64>>]) -> bool {
    let (header, words) = pack_frames(key.program(), frames, vec![]).unwrap();
    let proof = key.prove(statement, &header, &words).unwrap();
    key.verify(statement, &header, &proof)
}

fn main() {
    let mut checks = 0;
    for calls in [1usize, 3, 65] {
        let mut caller = Builder::new(2);
        let mut state = [caller.input(0), caller.input(1)];
        for _ in 0..calls {
            let result = caller.call(Word::constant(1), &state, 2);
            state = [result[0], result[1]];
        }
        let mut child = Builder::new(2);
        let (a, b) = (child.input(0), child.input(1));
        let internal_native = child.mul64(a, b);
        let output_native = child.mul64(internal_native, a);
        let internal_boolean = child.and(a, b);
        let rotated = child.rotate_left(a, 7);
        let output_boolean = child.and(internal_boolean, rotated);
        let program = DslProgram::compile(0, vec![caller.finish(&state),
            child.finish(&[output_native, output_boolean])]).unwrap();
        let input = [0xfedc_ba98_7654_3211, 0x1234_5678_abad_cafe];
        let execution = program.run(0, &input, |_, _, _, _| unreachable!()).unwrap();
        let statement = Statement {
            counts: execution.frames.iter().map(|rows| rows.len() as u32).collect(),
            public_input: [&input[..], &execution.outputs].concat(),
            initial_ram: vec![], final_ram: vec![], read_once: vec![], log_inv_rate: 1,
        };
        let (child_component, native_word, boolean_word, boolean_bit) = program.source.components
            .iter().enumerate().find_map(|(component, source)| {
                let Relation::MixedR1cs { boolean_words, rows, constraints } = &source.relation else {
                    return None;
                };
                if rows.len() < 2 || constraints.add.len() < 128 { return None; }
                let native = rows[0][2].terms.iter().find_map(|&(column, coefficient)| {
                    (coefficient == [1, 0] && column >= 64 * boolean_words)
                        .then_some((column - 63 * boolean_words) as usize)
                })?;
                let &bit = constraints.add[0].terms.first()?;
                Some((component, native, bit as usize / 64, bit as usize % 64))
            }).expect("a mixed child with internal native and Boolean products");
        for backend in [BooleanBackend::Rs64, BooleanBackend::Rs64Component] {
            let key = Verifier::from_rcs(&program.source, Profile { boolean: backend, ..Default::default() }).unwrap();
            assert!(accepts(&key, &statement, &execution.frames), "valid mixed {calls} {backend:?}");
            checks += 1;
            for (word, bit, kind) in [(native_word, 0, "native"), (boolean_word, boolean_bit, "Boolean")] {
                let mut bad = execution.frames.clone();
                let instance = bad[child_component].len() - 1;
                bad[child_component][instance][word] ^= 1u64 << bit;
                assert!(!accepts(&key, &statement, &bad), "invalid internal {kind} {calls} {backend:?}");
                checks += 1;
            }
            let mut bad_boundary = statement.clone();
            *bad_boundary.public_input.last_mut().unwrap() ^= 1;
            assert!(!accepts(&key, &bad_boundary, &execution.frames), "invalid call boundary {calls} {backend:?}");
            checks += 1;
        }
    }
    println!("mixed native/Boolean/bus full-proof checks passed: {checks}");
}
