mod generated {
    include!("wg1.rs");
}

fn main() {
    let mut out = [0; 3];
    let (state, records) = generated::wg1(ProgramState::default(), &[1, 5], &mut out);
    assert_eq!(out, [3, 3, 3]);
    assert_eq!(state.log, [10, 10, 3]);
    assert_eq!(
        records,
        [
            Instance {
                component: 0,
                inputs: vec![1, 5],
                advice: vec![3, 3]
            },
            Instance {
                component: 1,
                inputs: vec![5],
                advice: vec![1, 2]
            },
            Instance {
                component: 2,
                inputs: vec![10],
                advice: vec![1]
            },
            Instance {
                component: 2,
                inputs: vec![10],
                advice: vec![2]
            },
        ]
    );
    // Reuse application data while starting a fresh set of discovery records.
    let (state, records) = generated::wg1(state, &[2, 5], &mut out);
    assert_eq!(state.log, [10, 10, 3, 5, 4]);
    assert_eq!(records.len(), 2);
    assert_eq!(out, [4, 4, 5]);

    let mut state = ProgramState::default();
    let mut result = [0; 7];
    let x = 0x12345678_9abcdef0_23456789_abcdef12u128;
    let v = ((x << 63) ^ (x >> 65)).rotate_left(64);
    state.spawn(3, &[x as u64, (x >> 64) as u64, 1, 0x1234], &mut result);
    assert_eq!(
        result,
        [v as u64, (v >> 64) as u64, 0, 0, 0, 0x1234 << 48, 0xedcb]
    );
    let records = state.scheduler().take_records();
    assert_eq!(records[0].advice, &result[..3]);
    assert_eq!(state.log, [1, 77]);
}
