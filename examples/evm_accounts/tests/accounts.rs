#[path = "../../common/evm.rs"]
mod checks;

use evm::{Coordinator, Word};
use program::{GUARD, OPERAND, OWNER_BALANCE, WORDS};
use rcs::{Statement, dsl::build::BuiltProgram};
use sha3::{Digest, Keccak256};

fn word(n: u64) -> Word {
    [n, 0, 0, 0]
}

fn digest(code: &[u8]) -> Word {
    let h = Keccak256::digest(code);
    std::array::from_fn(|i| u64::from_be_bytes(h[24 - 8 * i..32 - 8 * i].try_into().unwrap()))
}

#[derive(Default)]
struct Case {
    mutable: bool,
    present: bool,
    nonce: u64,
    balance: Word,
    hash: Word,
    dst: Word,
    src: Word,
    len: Word,
    warm: bool,
}

fn success(gas: u64, height: u64, top: Word) -> Vec<u64> {
    let mut out = vec![0x1001, gas, height, WORDS as u64];
    out.extend(top);
    out.extend([GUARD; WORDS * 4]);
    out
}
const FAULT: &[u64] = &[0x1002, 0];

impl Case {
    fn execute(
        &self,
        op: &[u8],
        gas: u64,
        advice: Option<&[u8]>,
        expected: &[u64],
    ) -> (writer::Witness, Statement) {
        let mut inputs = digest(op).to_vec();
        inputs.extend([gas, self.warm as u64, self.present as u64, self.nonce]);
        for field in [self.balance, self.hash, self.dst, self.src, self.len] {
            inputs.extend(field);
        }
        inputs.push(self.mutable as u64);
        let mut state = Coordinator::default();
        state.supply_code(digest(op), op.to_vec());
        if let Some(code) = advice {
            state.supply_code(self.hash, code.to_vec());
        }
        let (rows, []) = witness::wg1(
            &mut program::State(state),
            inputs.as_slice().try_into().unwrap(),
        );
        let w = checks::write(&rows, 2);
        inputs.insert(0, 0x1000);
        let st = Statement {
            counts: w.components.iter().map(|c| c.count as u32).collect(),
            left: vec![inputs, expected.to_vec()],
            right: vec![],
            log_inv_rate: 1,
        };
        (w, st)
    }

    fn check(&self, p: &BuiltProgram, op: &[u8], gas: u64, advice: Option<&[u8]>, output: &[u64]) {
        let (w, st) = self.execute(op, gas, advice, output);
        assert!(
            checks::balanced(p, &w, st.left, st.right),
            "op {op:x?}, gas {gas}, warm {}",
            self.warm
        );
    }
}

#[test]
fn empty_program_stops() {
    use rcs::dsl::build::Program;
    let (rows, []) = witness::generate();
    let mut inputs = vec![0x1000];
    inputs.extend(program::Target::inputs());
    assert!(checks::balanced(
        &checks::build(),
        &checks::write(&rows, 2),
        vec![inputs, success(0, 5, OPERAND)],
        vec![],
    ));
}

#[test]
fn balance_and_code_reads() {
    checks::generated(check_account_reads);
}

fn check_account_reads() {
    let p = checks::build();
    let mut designation = vec![0xef, 1, 0];
    designation.extend([0; 19]);
    designation.push(4);
    let high = [31, 0, 1, 1 << 63];
    for (present, nonce, balance, code) in [
        (false, 0, word(0), &[][..]),
        (true, 0, word(0), &[]),
        (true, 1, word(0), &[]),
        (true, 0, high, &[]),
        (true, 0, word(0), &designation),
    ] {
        let hash = if present { digest(code) } else { word(0) };
        let expected = if nonce == 0 && balance == word(0) && code.is_empty() {
            word(0)
        } else {
            hash
        };
        for (warm, fee) in [(false, 2600), (true, 100)] {
            let case = Case {
                present,
                nonce,
                balance,
                hash,
                warm,
                ..Case::default()
            };
            for (op, value) in [
                (0x31, balance),
                (0x3b, word(code.len() as u64)),
                (0x3f, expected),
            ] {
                let advice = (op == 0x3b && !code.is_empty()).then_some(code);
                case.check(&p, &[op], fee, advice, &success(0, 5, value));
                case.check(&p, &[op], fee - 1, None, FAULT);
            }
        }
    }
    let case = Case::default();
    case.check(&p, &[0x47], 5, None, &success(0, 6, OWNER_BALANCE));
    case.check(&p, &[0x47], 4, None, FAULT);
}

fn copied(code: &[u8], dst: usize, src: usize, len: usize, gas: u64) -> Vec<u64> {
    let mut out = success(gas, 1, OPERAND);
    let mut ram = [0xa5; 32 * WORDS];
    out[3] = WORDS.max((dst + len).div_ceil(32)) as u64;
    for i in 0..len {
        if let Some(byte) = ram.get_mut(dst + i) {
            *byte = code.get(src.saturating_add(i)).copied().unwrap_or(0);
        }
    }
    for (x, b) in out[8..].iter_mut().zip(ram.as_chunks::<8>().0) {
        *x = u64::from_le_bytes(*b);
    }
    out
}

#[test]
fn copy_windows_gas_and_warmth() {
    checks::generated(check_copy_windows);
}

fn check_copy_windows() {
    let p = checks::build();
    let mut code: Vec<u8> = (0..167).map(|i| (i * 71 + 3) as u8).collect();
    code[..2].copy_from_slice(&[0x7f, 0x5b]); // Copy from inside a PUSH32 immediate.
    for (dst, src, len) in [
        (0usize, 1usize, 128usize),
        (0, 54, 128),  // five source words, final word only partly live
        (1, 159, 23),  // cross the source boundary and pad within one destination
        (30, 159, 23), // cross both boundaries before padding
        (30, 166, 23), // a single source word must not wrap into its prefix
        (1, 0, 33),
        (31, 166, 35),
        (32, 167, 32),
        (31, 31, 162),
    ] {
        let mut case = Case {
            present: true,
            hash: digest(&code),
            src: word(src as u64),
            dst: word(dst as u64),
            len: word(len as u64),
            ..Case::default()
        };
        for (warm, access) in [(false, 2600), (true, 100)] {
            case.warm = warm;
            let growth = (dst + len).div_ceil(32).saturating_sub(WORDS);
            let gas = access + 3 * (len.div_ceil(32) + growth) as u64;
            case.check(
                &p,
                &[0x3c],
                gas,
                Some(&code),
                &copied(&code, dst, src, len, 0),
            );
            case.check(&p, &[0x3c], gas - 1, None, FAULT);
        }
    }
    let mut case = Case {
        dst: word(31),
        len: word(33),
        ..Case::default()
    };
    let zeroes = copied(&[], 31, 0, 33, 1);
    case.check(&p, &[0x3c], 2607, None, &zeroes);
    case.present = true;
    case.hash = digest(&[]);
    case.check(&p, &[0x3c], 2607, None, &zeroes);
    case.hash = digest(&code);
    case.src = [0, 1, 0, 0];
    case.check(&p, &[0x3c], 2607, Some(&code), &zeroes);
    case.dst = [u64::MAX; 4];
    case.check(&p, &[0x3c], 50_000, None, FAULT);
    case.len = [u64::MAX; 4];
    case.check(&p, &[0x3c], 50_000, None, FAULT);
    // Empty copy ignores even a maximal offset. It still warms the address
    // on the stack, so BALANCE immediately after it costs exactly 100.
    case.len = word(0);
    case.balance = word(27);
    case.check(&p, &[0x3c, 0x31], 2700, None, &success(0, 1, case.balance));
    case.check(&p, &[0x3c, 0x31], 2699, None, FAULT);
}

#[test]
fn copy_stored_designation_and_bind_advice() {
    checks::generated(check_copy_binding);
}

fn check_copy_binding() {
    let p = checks::build();
    let mut code = vec![0xef, 1, 0];
    code.extend(1..=20);
    let case = Case {
        present: true,
        hash: digest(&code),
        dst: word(1),
        len: word(25),
        ..Case::default()
    };
    let expected = copied(&code, 1, 0, 25, 0);
    let (w, st) = case.execute(&[0x3c], 2603, Some(&code), &expected);
    assert!(checks::balanced(&p, &w, st.left.clone(), vec![]));
    #[cfg(feature = "proof")]
    {
        use rcs::{
            Verifier,
            verifier::{Profile, pack_wg2},
        };
        let key = Verifier::vspark(&p, Profile::default()).unwrap();
        let (h, words) = pack_wg2(key.program(), &w.components, &w.images.witness).unwrap();
        let proof = key.prove_owned(&st, &h, words).unwrap();
        key.verify(&st, &h, &proof).unwrap();
        let mut changed = st;
        changed.left[1][8] ^= 1 << 8;
        assert!(key.verify(&changed, &h, &proof).is_err());
    }
    code[3] ^= 1;
    let forged = copied(&code, 1, 0, 25, 0);
    let (w, st) = case.execute(&[0x3c], 2603, Some(&code), &forged);
    assert!(!checks::balanced(&p, &w, st.left, st.right));
}

#[test]
fn environment_scalars_and_index_bounds() {
    checks::generated(check_environment);
}

fn check_environment() {
    let p = checks::build();
    let field = |v| [v, 0, 0, 1 << 63];
    for op in [0x32, 0x3a, 0x41, 0x42, 0x43, 0x44, 0x45, 0x46, 0x48, 0x4a] {
        let value = match op {
            0x32 => [1, 2, 3, 0],
            0x41 => [11, 12, 13, 0],
            0x43 => word(300),
            _ => field(op as u64),
        };
        let case = Case::default();
        case.check(&p, &[op], 2, None, &success(0, 6, value));
        case.check(&p, &[op], 1, None, FAULT);
    }

    for (op, index, result) in [
        (0x40, word(299), field(299)),
        (0x40, word(44), field(44)),
        (0x40, word(43), word(0)),
        (0x40, word(300), word(0)),
        (0x40, word(301), word(0)),
        (0x40, [299, 1, 0, 0], word(0)),
        (0x40, [u64::MAX; 4], word(0)),
        (0x49, word(0), field(1000)),
        (0x49, word(1), field(1001)),
        (0x49, word(2), word(0)),
        (0x49, [0, 0, 0, 1], word(0)),
        (0x49, [u64::MAX; 4], word(0)),
    ] {
        // POP exposes the requested index in the destination operand.
        let program = [0x50, op];
        let gas = 2 + if op == 0x40 { 20 } else { 3 };
        let case = Case {
            dst: index,
            ..Case::default()
        };
        let expected = success(0, 4, result);
        case.check(&p, &program, gas, None, &expected);
        case.check(&p, &program, gas - 1, None, FAULT);
    }
    let (w, mut st) = Case::default().execute(&[0x32], 2, None, &success(0, 6, [1, 2, 3, 0]));
    st.left[1][4] ^= 1;
    assert!(!checks::balanced(&p, &w, st.left, st.right));
}

fn ram_word(i: usize) -> u64 {
    u64::from_le_bytes(std::array::from_fn(|j| (8 * i + j) as u8))
}

#[test]
fn logs_bind_topics_emitter_and_exact_memory() {
    checks::generated(check_log_memory);
}

fn check_log_memory() {
    let p = checks::build();
    for n in 0..=4u64 {
        let op = [0xa0 + n as u8];
        Case::default().check(&p, &op, 100_000, None, FAULT);
        for (offset, len) in [(0, 0), (31, 1), (0, 32), (1, 33), (31, 65), (159, 65)] {
            let end: usize = offset + len;
            let growth = end.div_ceil(32).saturating_sub(WORDS);
            let fee = 375 * (1 + n) + 8 * len as u64 + 3 * growth as u64;
            let case = Case {
                mutable: true,
                dst: if len == 0 {
                    [u64::MAX; 4]
                } else {
                    word(offset as u64)
                },
                len: word(len as u64),
                ..Case::default()
            };
            let top = if n == 4 {
                OPERAND
            } else {
                [10 + n, 11 + n, 12 + n, 13 + n]
            };
            let mut out = success(0, 5 - n, top);
            out[3] += growth as u64;
            for (i, lane) in out[8..].iter_mut().enumerate() {
                *lane = ram_word(i);
            }
            let (w, mut st) = case.execute(&op, fee, None, &out);
            st.left.push(vec![0x1003, 0x1000, 0, 0, n, len as u64]);
            for i in 0..n {
                st.left
                    .push(vec![0x1010 + i, 10 + i, 11 + i, 12 + i, 13 + i]);
            }
            for i in 0..len.div_ceil(32) {
                let mut chunk = vec![0x1020 + i as u64];
                for j in 0..4 {
                    let bytes = std::array::from_fn(|k| {
                        let pos = offset + 32 * i + 8 * j + k;
                        if pos < end && pos < WORDS * 32 {
                            pos as u8
                        } else {
                            0
                        }
                    });
                    chunk.push(u64::from_le_bytes(bytes));
                }
                st.left.push(chunk);
            }
            assert!(
                checks::balanced(&p, &w, st.left.clone(), vec![]),
                "LOG{n} offset={offset} len={len}"
            );
            case.check(&p, &op, fee - 1, None, FAULT);
            if n == 4 && offset == 31 && len == 65 {
                for (row, lane) in [(2, 1), (2, 4), (2, 5), (3, 1), (7, 1), (9, 4)] {
                    let mut changed = st.left.clone();
                    changed[row][lane] ^= 1;
                    assert!(!checks::balanced(&p, &w, changed, vec![]));
                }
                #[cfg(feature = "proof")]
                {
                    use rcs::{
                        Verifier,
                        verifier::{Profile, pack_wg2},
                    };
                    let key = Verifier::vspark(&p, Profile::default()).unwrap();
                    let (header, words) =
                        pack_wg2(key.program(), &w.components, &w.images.witness).unwrap();
                    let proof = key.prove_owned(&st, &header, words).unwrap();
                    key.verify(&st, &header, &proof).unwrap();
                    st.left[7][1] ^= 1;
                    assert!(key.verify(&st, &header, &proof).is_err());
                }
            }
        }
    }
    for (dst, len) in [([u64::MAX; 4], word(1)), (word(0), [0, 0, 0, 1])] {
        Case {
            mutable: true,
            dst,
            len,
            ..Case::default()
        }
        .check(&p, &[0xa0], 100_000, None, FAULT);
    }
}

#[test]
fn logs_follow_the_parent_journal_and_capture_data_before_reuse() {
    let p = checks::build();
    for (flag, count, owner, value) in [(0, 2, 11, 0xaabb), (1, 1, 12, 0xccdd)] {
        let (records, []) = witness::wg1_at::<0>(
            &mut program::State::default(),
            witness::id!(program::nested_logs),
            &[flag],
        );
        let w = checks::write(&records, 2);
        let mut row = vec![0x1040, flag, count, owner, 0, 0];
        row.extend(word(value));
        row.extend(word(value));
        assert!(checks::balanced(&p, &w, vec![row.clone()], vec![]));
        row[2] ^= 1;
        assert!(!checks::balanced(&p, &w, vec![row], vec![]));
    }
}

#[test]
fn selfdestruct_halts_and_commits_only_new_account_deletion() {
    let p = checks::build();
    // INVALID after SELFDESTRUCT catches a spurious fallthrough.
    let code = vec![0xff, 0xfe];
    let hash = digest(&code);
    for (created, alias, warm, live, amount) in [
        (false, false, false, false, 17),
        (false, false, true, true, 17),
        (false, true, true, true, 17),
        (false, false, false, false, 0),
        (true, true, true, false, 17),
        (true, false, false, false, 17),
        (true, false, true, true, 17),
        (true, false, true, false, 0),
    ] {
        let new_account = !alias && !live && amount != 0;
        let cost = 5000 + if warm { 0 } else { 2600 } + if new_account { 25000 } else { 0 };
        for (readonly, gas, ok) in [
            (false, cost, true),
            (false, cost + 1, true),
            (false, cost - 1, false),
            (true, cost, false),
        ] {
            let mut input = hash.to_vec();
            input.extend([
                gas,
                readonly as u64,
                created as u64,
                alias as u64,
                warm as u64,
                live as u64,
            ]);
            input.extend(word(amount));
            let mut state = Coordinator::default();
            state.supply_code(hash, code.clone());
            let (rows, []) = witness::wg1_at::<0>(
                &mut program::State(state),
                witness::id!(program::destruction),
                &input,
            );
            let w = checks::write(&rows, 2);
            input.insert(0, 0x1050);
            let mut output = if ok {
                vec![0x1051, gas - cost]
            } else {
                vec![0x1052, 0]
            };
            let deleted = ok && created;
            let sent = if ok && !alias { amount } else { 0 };
            let exists = live || sent > 0;
            let owner = if deleted {
                [word(0); 4]
            } else {
                [word(1), word(1), word(amount - sent), hash]
            };
            for field in owner {
                output.extend(field);
            }
            output.extend(word(if created { 2 } else { 0 }));
            for field in [
                word(exists as u64),
                word(0),
                word(live as u64 + sent),
                if exists { digest(&[]) } else { word(0) },
            ] {
                output.extend(field);
            }
            let st = Statement {
                counts: w.components.iter().map(|r| r.count as u32).collect(),
                left: vec![input, output],
                right: vec![],
                log_inv_rate: 1,
            };
            assert!(
                checks::balanced(&p, &w, st.left.clone(), vec![]),
                "created={created} alias={alias} live={live} gas={gas} readonly={readonly}"
            );
            #[cfg(feature = "proof")]
            if ok && created && new_account && gas == cost {
                use rcs::{
                    Verifier,
                    verifier::{Profile, pack_wg2},
                };
                let key = Verifier::vspark(&p, Profile::default()).unwrap();
                let (header, words) =
                    pack_wg2(key.program(), &w.components, &w.images.witness).unwrap();
                let proof = key.prove_owned(&st, &header, words).unwrap();
                key.verify(&st, &header, &proof).unwrap();
                let mut changed = st;
                changed.left[1][2] = 1;
                assert!(key.verify(&changed, &header, &proof).is_err());
            }
        }
    }
}
