//! Connected opcode witness generation for the direct word catalogue.
//!
//! This intentionally supports an explicit execution subset. Every read is
//! supplied from one actual history map, every successor is checked against
//! bytecode execution, and the public statement fixes initial/final resources.
//! It does not claim transaction admission or authenticated Ethereum state.
use rcs::dsl::word::{Compiled, Execution, link::Boundary};
use std::collections::BTreeMap;

pub type Word = [u64; 4];
pub type Frames = Vec<Vec<Vec<u64>>>;
pub type Outcome<T> = Result<T, Box<dyn std::error::Error>>;
type Key = (u64, u64, u64);
type Cell = (u64, Word);
type Inputs = BTreeMap<String, u64>;
const RUN: u64 = 7;
const FRAME: u64 = 11;
const CODE: u64 = 13;
const INITIAL_GAS: u64 = 4_000_000_000;

pub struct Trace {
    pub frames: Frames,
    pub boundary: Boundary,
    pub bytecode: Vec<u8>,
    pub opcode_counts: BTreeMap<String, u64>,
    pub gas_used: u64,
    pub opcode_visits: u64,
    pub final_result: Word,
    pub first_add: (usize, usize),
}

fn assign(inputs: &mut Inputs, prefix: &str, words: Word) {
    for (limb, value) in words.into_iter().enumerate() {
        inputs.insert(format!("{prefix}_{limb}"), value);
    }
}

fn code_word(bytes: &[u8]) -> Word {
    let mut out = [0; 4];
    for (offset, &byte) in bytes.iter().enumerate() {
        out[3 - offset / 8] |= u64::from(byte) << (8 * (7 - offset % 8));
    }
    out
}

fn push(code: &mut Vec<u8>, bytes: &[u8]) {
    assert!((1..=32).contains(&bytes.len()));
    code.push(0x5f + bytes.len() as u8);
    code.extend_from_slice(bytes);
}

fn word_bytes(word: Word) -> Vec<u8> {
    word.into_iter().rev().flat_map(u64::to_be_bytes).collect()
}

fn add(left: Word, right: Word, subtract: bool) -> Word {
    let mut carry = subtract;
    std::array::from_fn(|i| {
        let operand = if subtract { !right[i] } else { right[i] };
        let (sum, first) = left[i].overflowing_add(operand);
        let (sum, second) = sum.overflowing_add(u64::from(carry));
        carry = first || second;
        sum
    })
}

fn bitmap(code: &[u8]) -> Vec<Word> {
    let mut result = vec![[0; 4]; code.len().div_ceil(32)];
    let mut pc = 0;
    while pc < code.len() {
        let opcode = code[pc];
        if opcode == 0x5b {
            result[pc / 32][0] |= 1 << (pc % 32);
        }
        pc += 1 + if (0x60..=0x7f).contains(&opcode) {
            usize::from(opcode - 0x5f)
        } else {
            0
        };
    }
    result
}

fn memory_tuple(key: Key, cell: Cell) -> Vec<u64> {
    [vec![1, key.0, key.1, key.2, cell.0], cell.1.to_vec()].concat()
}

fn fetch_cell(cells: &BTreeMap<Key, Cell>, space: u64, index: usize) -> Cell {
    *cells
        .get(&(space, if space == 3 { FRAME } else { CODE }, index as u64))
        .unwrap()
}

fn check_and_apply(execution: &Execution, cells: &mut BTreeMap<Key, Cell>) {
    for tuple in &execution.receives {
        if tuple[0] == 1 {
            assert_eq!(tuple.len(), 9);
            let key = (tuple[1], tuple[2], tuple[3]);
            assert_eq!(
                cells.get(&key),
                Some(&(tuple[4], tuple[5..9].try_into().unwrap())),
                "actual history read {tuple:?}"
            );
        }
    }
    for tuple in &execution.sends {
        if tuple[0] == 1 {
            let key = (tuple[1], tuple[2], tuple[3]);
            assert!(
                cells.contains_key(&key),
                "write to undeclared resource {key:?}"
            );
            cells.insert(key, (tuple[4], tuple[5..9].try_into().unwrap()));
        }
    }
}

pub fn generate(all: &[Compiled], iterations: u32, salt: u64) -> Outcome<Trace> {
    if iterations == 0 || u64::from(iterations) * 44 + 8 >= INITIAL_GAS {
        return Err("loop count must be positive and fit the admitted 32-bit gas budget".into());
    }
    let seed = [
        salt.wrapping_mul(0x9e3779b97f4a7c15),
        u64::MAX,
        0x5b5b5b5b5b5b5b5b,
        salt ^ 17,
    ];
    let increment = [u64::MAX - salt, 3, salt.rotate_left(13), 7];
    let mask = [
        0xa5a5a5a5a5a5a5a5 ^ salt,
        0x5b,
        u64::MAX,
        salt.rotate_right(9),
    ];
    let mut code = vec![];
    push(&mut code, &word_bytes(seed));
    push(&mut code, &iterations.to_be_bytes());
    let destination = code.len();
    assert!(destination < 256);
    code.extend([0x5b, 0x90]);
    push(&mut code, &word_bytes(increment));
    code.push(0x01);
    push(&mut code, &word_bytes(mask));
    code.extend([0x18, 0x90]);
    push(&mut code, &[1]);
    code.extend([0x90, 0x03, 0x80]);
    push(&mut code, &[destination as u8]);
    code.extend([0x57, 0x50, 0x00]);
    let mut cells = BTreeMap::new();
    for index in 0..4 {
        cells.insert((3, FRAME, index), (0, [0; 4]));
    }
    // Match the existing code-finalization padded-ROM convention: q+2 cells.
    let mut padded = code.clone();
    padded.resize((code.len() / 32 + 2) * 32, 0);
    for (index, bytes) in padded.chunks_exact(32).enumerate() {
        cells.insert((5, CODE, index as u64), (0, code_word(bytes)));
    }
    for (index, word) in bitmap(&code).into_iter().enumerate() {
        cells.insert((1, CODE, index as u64), (0, word));
    }
    let initial = cells.clone();
    let mut stack = Vec::<Word>::new();
    let mut pc = 0usize;
    let mut clock = 1;
    let mut gas = INITIAL_GAS;
    let mut control = vec![
        2,
        u64::from(code[0]),
        RUN,
        clock,
        FRAME,
        CODE,
        1,
        gas,
        code.len() as u64,
    ];
    let initial_control = control.clone();
    let directory: BTreeMap<_, _> = all
        .iter()
        .enumerate()
        .map(|(i, c)| (c.source().name.as_str(), i))
        .collect();
    let mut frames = vec![vec![]; all.len()];
    let mut opcode_counts = BTreeMap::new();
    let mut visits = 0;
    let mut first_add = None;
    let terminal = loop {
        let opcode = code[pc];
        let height = stack.len();
        assert_eq!(
            control,
            vec![
                2,
                u64::from(opcode),
                RUN,
                clock,
                FRAME,
                CODE,
                pc as u64 + 1,
                gas | ((height as u64) << 32),
                code.len() as u64
            ]
        );
        let mut inputs = Inputs::from_iter(
            [
                ("run", RUN),
                ("frame", FRAME),
                ("code", CODE),
                ("clock", clock),
                ("pc", pc as u64 + 1),
                ("hot", gas | ((height as u64) << 32)),
                ("code_size", code.len() as u64),
                ("source_opcode", u64::from(opcode)),
            ]
            .map(|(name, value)| (name.into(), value)),
        );
        let next_byte = pc + 1;
        let mut ordinary_code = true;
        let name = match opcode {
            0x01 | 0x03 | 0x16 | 0x17 | 0x18 => {
                let (top_time, top) = fetch_cell(&cells, 3, height - 1);
                let (lower_time, lower) = fetch_cell(&cells, 3, height - 2);
                assign(&mut inputs, "stack_top", top);
                assign(&mut inputs, "stack_lower", lower);
                inputs.insert("top_time".into(), top_time);
                inputs.insert("lower_time".into(), lower_time);
                let mnemonic = match opcode {
                    1 => "ADD",
                    3 => "SUB",
                    0x16 => "AND",
                    0x17 => "OR",
                    _ => "XOR",
                };
                format!("opcode_{mnemonic}_0x{opcode:02X}_variant_1")
            }
            0x60..=0x7f => {
                ordinary_code = false;
                let (time, value) = fetch_cell(&cells, 3, height);
                assign(&mut inputs, "stack_destination", value);
                inputs.insert("destination_time".into(), time);
                for (prefix, index, time_name) in [
                    ("code_first", next_byte / 32, "first_time"),
                    ("code_second", next_byte / 32 + 1, "second_time"),
                ] {
                    let (time, value) = fetch_cell(&cells, 5, index);
                    assign(&mut inputs, prefix, value);
                    inputs.insert(time_name.into(), time);
                }
                format!(
                    "opcode_family_PUSH1_0x60_to_PUSH32_0x7F_alignment_{}",
                    (next_byte % 32) / 8
                )
            }
            0x80..=0x8f | 0x90..=0x9f => {
                let swap = opcode >= 0x90;
                let depth = usize::from(opcode - if swap { 0x90 } else { 0x80 }) + 1;
                let pairs = if swap {
                    [
                        ("stack_top", "top_time", height - 1),
                        ("stack_selected", "selected_time", height - 1 - depth),
                    ]
                } else {
                    [
                        ("stack_selected", "selected_time", height - depth),
                        ("stack_destination", "destination_time", height),
                    ]
                };
                for (prefix, time_name, index) in pairs {
                    let (time, value) = fetch_cell(&cells, 3, index);
                    assign(&mut inputs, prefix, value);
                    inputs.insert(time_name.into(), time);
                }
                if swap {
                    "opcode_family_SWAP1_0x90_to_SWAP16_0x9F_variant_1".into()
                } else {
                    "opcode_family_DUP1_0x80_to_DUP16_0x8F_variant_1".into()
                }
            }
            0x57 => {
                ordinary_code = false;
                let (time, target) = fetch_cell(&cells, 3, height - 1);
                assign(&mut inputs, "stack_target", target);
                inputs.insert("top_time".into(), time);
                let (time, condition) = fetch_cell(&cells, 3, height - 2);
                assign(&mut inputs, "stack_condition", condition);
                inputs.insert("condition_time".into(), time);
                let taken = condition != [0; 4];
                let (time, payload) = fetch_cell(
                    &cells,
                    if taken { 1 } else { 5 },
                    if taken {
                        target[0] as usize / 32
                    } else {
                        next_byte / 32
                    },
                );
                assign(&mut inputs, "code_word", payload);
                inputs.insert("code_time".into(), time);
                "opcode_JUMPI_0x57_variant_1".into()
            }
            0x50 => "opcode_POP_0x50_variant_1".into(),
            0x5b => "opcode_JUMPDEST_0x5B_variant_1".into(),
            0 => {
                ordinary_code = false;
                "opcode_STOP_0x00_variant_1".into()
            }
            _ => return Err(format!("unsupported direct-word trace opcode 0x{opcode:02X}").into()),
        };
        if ordinary_code {
            let (time, payload) = fetch_cell(&cells, 5, next_byte / 32);
            assign(&mut inputs, "code_word", payload);
            inputs.insert("code_time".into(), time);
        }
        let component = *directory
            .get(name.as_str())
            .ok_or_else(|| format!("catalogue lacks {name}"))?;
        let arguments = all[component]
            .source()
            .inputs
            .iter()
            .map(|input| {
                inputs
                    .get(&input.name)
                    .copied()
                    .ok_or_else(|| format!("{name}: missing actual input {}", input.name))
            })
            .collect::<Result<Vec<_>, _>>()?;
        let execution = all[component].generate(&arguments)?;
        assert!(execution.calls.is_empty());
        assert_eq!(
            execution
                .receives
                .iter()
                .filter(|tuple| tuple[0] == 2)
                .collect::<Vec<_>>(),
            vec![&control]
        );
        check_and_apply(&execution, &mut cells);
        if opcode == 1 && first_add.is_none() {
            first_add = Some((component, frames[component].len()));
        }
        frames[component].push(execution.frame);
        *opcode_counts.entry(format!("0x{opcode:02X}")).or_default() += 1;
        visits += 1;
        if opcode == 0 {
            let expected = vec![16, RUN, FRAME, clock, 0, gas, 0, 0, 0];
            assert_eq!(execution.sends, vec![expected.clone()]);
            break expected;
        }
        let cost = match opcode {
            0x50 => 2,
            0x5b => 1,
            0x57 => 10,
            _ => 3,
        };
        gas = gas
            .checked_sub(cost)
            .ok_or("reference execution ran out of gas")?;
        let mut successor = next_byte;
        match opcode {
            0x01 | 0x03 | 0x16 | 0x17 | 0x18 => {
                let top = stack.pop().unwrap();
                let lower = stack.pop().unwrap();
                stack.push(match opcode {
                    1 => add(top, lower, false),
                    3 => add(top, lower, true),
                    0x16 => std::array::from_fn(|i| top[i] & lower[i]),
                    0x17 => std::array::from_fn(|i| top[i] | lower[i]),
                    _ => std::array::from_fn(|i| top[i] ^ lower[i]),
                });
            }
            0x60..=0x7f => {
                let width = usize::from(opcode - 0x5f);
                let mut bytes = [0; 32];
                bytes[32 - width..].copy_from_slice(&code[next_byte..next_byte + width]);
                stack.push(code_word(&bytes));
                successor += width;
            }
            0x80..=0x8f => stack.push(stack[stack.len() - usize::from(opcode - 0x7f)]),
            0x90..=0x9f => {
                let top = stack.len() - 1;
                stack.swap(top, top - usize::from(opcode - 0x8f));
            }
            0x50 => {
                stack.pop().unwrap();
            }
            0x57 => {
                let target = stack.pop().unwrap();
                let condition = stack.pop().unwrap();
                if condition != [0; 4] {
                    assert_eq!(&target[1..], &[0; 3]);
                    successor = target[0] as usize;
                    assert_eq!(code[successor], 0x5b);
                }
            }
            0x5b => {}
            _ => unreachable!(),
        }
        for (index, &value) in stack.iter().enumerate() {
            assert_eq!(
                fetch_cell(&cells, 3, index).1,
                value,
                "independent stack result at {pc}"
            );
        }
        clock += 1;
        pc = successor;
        control = vec![
            2,
            u64::from(code[pc]),
            RUN,
            clock,
            FRAME,
            CODE,
            pc as u64 + 1,
            gas | ((stack.len() as u64) << 32),
            code.len() as u64,
        ];
        assert_eq!(
            execution
                .sends
                .iter()
                .filter(|tuple| tuple[0] == 2)
                .collect::<Vec<_>>(),
            vec![&control]
        );
    };
    let mut expected = seed;
    for _ in 0..iterations {
        expected = add(expected, increment, false);
        expected = std::array::from_fn(|i| expected[i] ^ mask[i]);
    }
    assert_eq!(stack, vec![expected]);
    assert_eq!(INITIAL_GAS - gas, 44 * u64::from(iterations) + 8);
    assert_eq!(visits, 13 * u64::from(iterations) + 4);
    let mut boundary = Boundary::default();
    boundary.resources.sends.push(initial_control);
    boundary.resources.receives.push(terminal);
    for (&key, &cell) in &initial {
        boundary.resources.sends.push(memory_tuple(key, cell));
    }
    for (&key, &cell) in &cells {
        boundary.resources.receives.push(memory_tuple(key, cell));
    }
    Ok(Trace {
        frames,
        boundary,
        bytecode: code,
        opcode_counts,
        gas_used: INITIAL_GAS - gas,
        opcode_visits: visits,
        final_result: expected,
        first_add: first_add.unwrap(),
    })
}
