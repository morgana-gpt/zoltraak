use rcs::{
    Protocol,
    dsl::build::{
        Builder, CallConvention, component, component_registry, custom::keccak, id, primitives::xor,
    },
};

#[component(unconstr_inputs = [3, 3])]
fn gaps(b: &mut Builder) {
    let x = b.to_wtns(b.unconstr_input(0));
    let y = b.to_wtns(b.unconstr_input(1));
    let zero = b.apply(xor, (x, x));
    // Three-bit lanes have four-bit slots. Keep the leading zero row,
    // the hole and the live row. The cancelled last row adds no width.
    b.assert_and(zero, zero, zero);
    b.assert_and(x, y, zero);
    b.assert_and(zero, zero, zero);
    let z = b.constant(128, &[0, 0]);
    let one = b.constant(128, &[1, 0]);
    b.assert_field_mul(z, z, z);
    b.assert_field_mul(one, one, one);
    b.assert_field_mul(z, z, z);
    // Both tuple boundaries and live prefixes cross machine words.
    let zeros = b.constant(65, &[0, 0]);
    let two = b.constant(3, &[2]);
    b.left(&[x, zeros]);
    b.left(&[zeros, two, zeros]);
    b.right(&[y, zero]);
}

#[test]
fn trailing_zeros_do_not_hide_internal_gaps_or_affine_constants() {
    let built = component_registry!(gaps)
        .target(gaps::ID)
        .build(&())
        .unwrap();
    built.binary_definitions()[0]
        .extract(|a| vec![vec![a[0][0] ^ a[1][0]]])
        .unwrap();
    let key = Protocol::vspark(&built, Default::default()).unwrap();
    let report = key.program_stats().unwrap();
    let row = &report.components[0];
    assert_eq!(report.vspark, built.lower_vspark().stats());
    assert_eq!(row.witness_bits, 7);
    assert_eq!(row.boolean_targets, 7);
    assert_eq!(row.field_targets, 2);
    assert_eq!(row.io_bits, 3 + 67 + 3);
    assert!(row.vspark_ops > 0);
    assert_eq!(row.vspark_ops, report.total.vspark_ops);
    #[cfg(feature = "prover")]
    {
        let stats = key.matrix().linear_layer_stats().unwrap();
        let (rows, cols) = key.matrix().support();
        assert_eq!(stats.support_rows, rows.len());
        assert_eq!(stats.support_columns, cols.len());
        assert_eq!(stats.nonzeros, key.program().tensor.len());
        assert!(stats.nonzeros >= stats.copies + stats.weighted + stats.packed_columns);
        let wg2 = Protocol::vspark_wg2_only(&built, Default::default()).unwrap();
        assert!(wg2.program().tensor.is_empty());
        assert_eq!(Some(stats), wg2.matrix().linear_layer_stats());
        let bare = Protocol::naive(built.lower_sparse(Default::default()).unwrap()).unwrap();
        assert!(bare.matrix().linear_layer_stats().is_none());
    }
    assert!(key.execution_stats(&[]).is_err());
    assert!(key.execution_stats(&[2, 3]).is_err());
}

#[component(wtns_inputs = [64])]
fn first(b: &mut Builder) {
    b.wtns_return([b.wtns_input(0)]);
}
#[component(wtns_inputs = [64])]
fn second(b: &mut Builder) {
    b.wtns_return([b.wtns_input(0)]);
}

#[test]
fn shared_definitions_are_counted_once_and_execution_includes_zeros() {
    let built = component_registry!(first, second)
        .target(first::ID)
        .build(&())
        .unwrap();
    let maps = built.lower_vspark().stats();
    let key = Protocol::vspark(&built, Default::default()).unwrap();
    let report = key.program_stats().unwrap();
    for row in &report.components {
        assert_eq!(row.witness_bits, 64);
        // Argument, result, 64-bit target and one live terminator bit.
        assert_eq!(row.io_bits, 64 + 64 + 64 + 1);
        assert!(row.vspark_ops > 0);
    }
    assert_eq!(report.total.witness_bits, 128);
    assert_eq!(report.total.io_bits, 386);
    assert_eq!(
        report.total.vspark_ops,
        maps.binary_bytes / 2 + maps.mul_power + maps.placements
    );
    assert_eq!(report.total.vspark_ops, report.components[0].vspark_ops);
    let run = key.execution_stats(&[0, 17]).unwrap();
    assert_eq!(
        run.calls().collect::<Vec<_>>(),
        [
            (0, report.components[0].name, 0),
            (1, report.components[1].name, 17),
        ]
    );
    let display = run.to_string();
    assert!(display.lines().nth(1).unwrap().ends_with("\t0"));
    assert!(display.lines().nth(2).unwrap().ends_with("\t17"));
    assert_eq!(report.to_string().lines().count(), 4);
}

#[component]
fn caller<C: CallConvention>(b: &mut Builder<C>) {
    let x = b.constant(64, &[7]);
    b.constrain_call(id!(first), &[x], &[x]);
    b.left(&[x]);
    b.right(&[x]);
}

#[test]
fn io_combines_call_ports_and_ordinary_tuples() {
    let built = component_registry!(caller, first)
        .target(caller::ID)
        .build(&())
        .unwrap();
    let key = Protocol::vspark(&built, Default::default()).unwrap();
    let report = key.program_stats().unwrap();
    // The caller also sends and receives 7, each with three live bits.
    let call = 64 + 64 + 64 + 1;
    assert_eq!(report.components[0].io_bits, call + 3 + 3);
    assert_eq!(report.components[1].io_bits, call);
    assert_eq!(report.total.io_bits, 2 * call + 6);
}

#[test]
fn keccak_uses_committed_states_and_fixed_port() {
    let built = component_registry!(keccak)
        .target(keccak::ID)
        .build(&())
        .unwrap();
    let key = Protocol::vspark(&built, Default::default()).unwrap();
    let report = key.program_stats().unwrap();
    let row = &report.components[0];
    assert_eq!(row.witness_bits, 3 * 1600);
    assert_eq!(row.io_bits, 52 * 64);
    assert_eq!((row.boolean_targets, row.field_targets), (0, 0));
    assert_eq!(row.vspark_ops, 1 + 50);
    let raw = built.lower_vspark().stats();
    assert_eq!(report.vspark.placements, raw.placements + 50);
    assert!(report.vspark.dictionary_bytes > raw.dictionary_bytes);
    #[cfg(feature = "prover")]
    {
        let wg2 = Protocol::vspark_wg2_only(&built, Default::default()).unwrap();
        assert_eq!(key.program_id(), wg2.program_id());
        assert_eq!(report, wg2.program_stats().unwrap());
        assert_eq!(key.channel_stats().unwrap(), wg2.channel_stats().unwrap());
        let linear = key.matrix().linear_layer_stats().unwrap();
        assert_eq!(Some(linear), wg2.matrix().linear_layer_stats());
        assert_eq!(linear.packed_columns, 50 * 64);
        assert_eq!(linear.nonzeros, 50 * 64);
        let report = key.program_report(&[[&[], &[]]]).unwrap();
        assert_eq!(report.tuple_bits[0][1], [52 * 64]);
        assert!(key.program_report(&[]).is_err());
    }
    assert!(
        Protocol::naive(built.lower_sparse(Default::default()).unwrap())
            .unwrap()
            .program_stats()
            .is_err()
    );
}
