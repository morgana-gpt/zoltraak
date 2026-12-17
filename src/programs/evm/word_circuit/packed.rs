//! Bespoke packed-hot lowering of the published optimistic ADD/SUB bodies.
//!
//! The hot carrier is gas32 | height11<<32 | memory21<<43, matching the
//! existing nine-word control codec. Bit projections occur in local AND
//! checks or in the total logical decoder, never in the F64 universal map.
//! This front end still requires a local Boolean implementation of Window.
use super::*;

pub const WITNESS_WORDS: usize = 36;
const RUN: u32 = 0;
const FRAME: u32 = 1;
const CODE: u32 = 2;
const CLOCK: u32 = 3;
const PC: u32 = 4;
const HOT: u32 = 5;
const CODE_SIZE: u32 = 6;
const CODE_WORDS: u32 = 7;
const TOP_WORDS: u32 = 11;
const LOWER_WORDS: u32 = 15;
const TOP_TIME: u32 = 19;
const LOWER_TIME: u32 = 20;
const CODE_TIME: u32 = 21;
const SUM_WORDS: u32 = 22;
const CLOCK_NEXT: u32 = 26;
const PC_NEXT: u32 = 27;
const HOT_NEXT: u32 = 28;
const HEIGHT_ONE: u32 = 29;
const HEIGHT_TWO: u32 = 30;
const PC_LOW: u32 = 31;
const FETCHED: u32 = 32;
const TIME_DIFFERENCES: u32 = 33;
const HOT_CHARGE: u64 = 3 + (1u64 << 32);
const HEIGHT_MASK: u64 = ((1u64 << 11) - 1) << 32;
const CARRY_TAPS: u64 = (1u64 << 32) | (1u64 << 43);

fn column(index: u32) -> AffineWord {
    AffineWord::column(index)
}
fn columns(first: u32, count: u32) -> Vec<AffineWord> {
    (first..first + count).map(column).collect()
}

#[derive(Clone, Debug)]
pub struct PackedArithmetic {
    source: NamedCircuit,
    chiplets: Vec<ChipletCall>,
    sends: Vec<Vec<AffineWord>>,
    receives: Vec<Vec<AffineWord>>,
    subtract: bool,
}

#[derive(Clone, Debug)]
pub struct Decoded {
    pub inputs: Vec<u64>,
    pub source_results: Vec<u64>,
    pub outputs: Vec<u64>,
}

#[derive(Clone, Debug)]
pub struct PackedExecution {
    pub frame: Vec<u64>,
    /// Total source evaluation, including rejected-state diagnostic outputs.
    pub source_outputs: Vec<u64>,
    pub source_admitted: bool,
    /// The already-existing packed-control boundary, including memory21.
    pub context_canonical: bool,
    pub admitted: bool,
    /// These use the actual packed nine-word control ABI.
    pub sends: Vec<Vec<u64>>,
    pub receives: Vec<Vec<u64>>,
}

impl PackedArithmetic {
    pub fn source(&self) -> &NamedCircuit {
        &self.source
    }
    pub fn chiplets(&self) -> &[ChipletCall] {
        &self.chiplets
    }
    pub fn sends(&self) -> &[Vec<AffineWord>] {
        &self.sends
    }
    pub fn receives(&self) -> &[Vec<AffineWord>] {
        &self.receives
    }

    pub fn compile(source: &NamedCircuit) -> Result<Self> {
        source.validate()?;
        let subtract = match source.name.as_str() {
            "opcode_ADD_0x01_variant_1" => false,
            "opcode_SUB_0x03_variant_1" => true,
            _ => {
                return Err(invalid(
                    "packed arithmetic lowering requires optimistic ADD/SUB",
                ));
            }
        };
        if source != &canonical_source(subtract) {
            return Err(invalid(
                "packed arithmetic source does not match the reviewed descriptor",
            ));
        }
        let mut chiplets = vec![];
        let mut call = |signature: SignatureDescriptor, ports: Vec<AffineWord>| {
            chiplets.push(ChipletCall { signature, ports });
        };
        for limb in 0..4 {
            let a = column(TOP_WORDS + limb);
            let b = xor(
                &column(LOWER_WORDS + limb),
                &constant(if subtract { u64::MAX } else { 0 }),
            );
            let (exit, next) = if limb == 3 {
                (AddExit::Modular, constant(0))
            } else {
                (
                    AddExit::Continue,
                    xor(
                        &xor(
                            &column(TOP_WORDS + limb + 1),
                            &xor(
                                &column(LOWER_WORDS + limb + 1),
                                &constant(if subtract { u64::MAX } else { 0 }),
                            ),
                        ),
                        &column(SUM_WORDS + limb + 1),
                    ),
                )
            };
            call(
                SignatureDescriptor::AddCarry64(Add64Layout {
                    initial_carry: (limb == 0).then_some(subtract),
                    exit,
                }),
                vec![a, b, column(SUM_WORDS + limb), next],
            );
        }
        for (before, after) in [(CLOCK, CLOCK_NEXT), (PC, PC_NEXT)] {
            call(
                SignatureDescriptor::AddCarry64(Add64Layout {
                    initial_carry: Some(false),
                    exit: AddExit::BindBoolean,
                }),
                vec![column(before), constant(1), column(after), constant(0)],
            );
        }
        call(
            SignatureDescriptor::AddCarry64(Add64Layout {
                initial_carry: Some(true),
                exit: AddExit::BindBoolean,
            }),
            vec![
                column(HOT),
                constant(!HOT_CHARGE),
                column(HOT_NEXT),
                constant(1),
            ],
        );
        let hot_carries = xor(
            &xor(&column(HOT), &constant(!HOT_CHARGE)),
            &column(HOT_NEXT),
        );
        call(
            SignatureDescriptor::And64,
            vec![hot_carries, constant(CARRY_TAPS), constant(CARRY_TAPS)],
        );
        // h1 is the post-pop height. Its10-bit bound and h2+1=h1 imply
        // 2<=oldHeight<=1024 without an independent64-bit bound comparator.
        call(
            SignatureDescriptor::And64,
            vec![column(HEIGHT_ONE), constant(!mask(10)), constant(0)],
        );
        call(
            SignatureDescriptor::And64,
            vec![
                column(HOT_NEXT),
                constant(HEIGHT_MASK),
                scale(&column(HEIGHT_ONE), 1u64 << 32),
            ],
        );
        call(
            SignatureDescriptor::AddCarry64(Add64Layout {
                initial_carry: Some(false),
                exit: AddExit::BindBoolean,
            }),
            vec![
                column(HEIGHT_TWO),
                constant(1),
                column(HEIGHT_ONE),
                constant(0),
            ],
        );
        for (index, previous) in [TOP_TIME, LOWER_TIME, CODE_TIME].into_iter().enumerate() {
            call(
                SignatureDescriptor::AddCarry64(Add64Layout {
                    initial_carry: Some(true),
                    exit: AddExit::BindBoolean,
                }),
                vec![
                    column(previous),
                    xor(&column(CLOCK), &constant(u64::MAX)),
                    column(TIME_DIFFERENCES + index as u32),
                    constant(0),
                ],
            );
        }
        call(
            SignatureDescriptor::And64,
            vec![column(PC), constant(31), column(PC_LOW)],
        );
        let mut window_ports = columns(CODE_WORDS, 4);
        window_ports.extend([
            scale(&xor(&column(PC_LOW), &constant(31)), 8),
            column(FETCHED),
        ]);
        call(
            SignatureDescriptor::PendingWindow { words: 4, width: 8 },
            window_ports,
        );

        let opcode = if subtract { 3 } else { 1 };
        let code_index = scale(&xor(&column(PC), &column(PC_LOW)), K(1u64 << 5).inv().0);
        let control_in = vec![
            constant(2),
            constant(opcode),
            column(RUN),
            column(CLOCK),
            column(FRAME),
            column(CODE),
            column(PC),
            column(HOT),
            column(CODE_SIZE),
        ];
        let control_out = vec![
            constant(2),
            column(FETCHED),
            column(RUN),
            column(CLOCK_NEXT),
            column(FRAME),
            column(CODE),
            column(PC_NEXT),
            column(HOT_NEXT),
            column(CODE_SIZE),
        ];
        let memory =
            |space: u64, owner: u32, index: AffineWord, time: u32, words: Vec<AffineWord>| {
                let mut tuple = vec![
                    constant(1),
                    constant(space),
                    column(owner),
                    index,
                    column(time),
                ];
                tuple.extend(words);
                tuple
            };
        let receives = vec![
            control_in,
            memory(
                3,
                FRAME,
                column(HEIGHT_ONE),
                TOP_TIME,
                columns(TOP_WORDS, 4),
            ),
            memory(
                3,
                FRAME,
                column(HEIGHT_TWO),
                LOWER_TIME,
                columns(LOWER_WORDS, 4),
            ),
            memory(
                5,
                CODE,
                code_index.clone(),
                CODE_TIME,
                columns(CODE_WORDS, 4),
            ),
        ];
        let sends = vec![
            control_out,
            memory(3, FRAME, column(HEIGHT_ONE), CLOCK, columns(TOP_WORDS, 4)),
            memory(3, FRAME, column(HEIGHT_TWO), CLOCK, columns(SUM_WORDS, 4)),
            memory(5, CODE, code_index, CLOCK, columns(CODE_WORDS, 4)),
        ];
        Ok(Self {
            source: source.clone(),
            chiplets,
            sends,
            receives,
            subtract,
        })
    }

    /// Total logical projection. Even a malformed physical frame decodes to
    /// finite source values; only chiplet satisfaction makes the trace valid.
    pub fn decode(&self, frame: &[u64]) -> Result<Decoded> {
        if frame.len() != WITNESS_WORDS {
            return Err(witness_error("packed arithmetic frame arity"));
        }
        let get = |column: u32| frame[column as usize];
        let mut inputs = vec![0; 25];
        inputs[..5].copy_from_slice(&frame[..5]);
        inputs[5] = get(HOT) & mask(32);
        inputs[6] = get(HOT) >> 32 & mask(11);
        inputs[7] = get(CODE_SIZE);
        inputs[8..12].copy_from_slice(&frame[CODE_WORDS as usize..TOP_WORDS as usize]);
        inputs[12..16].copy_from_slice(&frame[TOP_WORDS as usize..LOWER_WORDS as usize]);
        inputs[16..20].copy_from_slice(&frame[LOWER_WORDS as usize..TOP_TIME as usize]);
        inputs[20..23].copy_from_slice(&frame[TOP_TIME as usize..SUM_WORDS as usize]);
        // Source input23 is unused by every output, zero pin and port.
        inputs[24] = get(HOT) >> 43;
        let low = get(PC_LOW);
        let code_index = (K(get(PC) ^ low) * K(1u64 << 5).inv()).0;
        let mut source_results = frame[SUM_WORDS as usize..CLOCK_NEXT as usize].to_vec();
        source_results.extend([
            get(CLOCK_NEXT),
            get(PC_NEXT),
            inputs[5],
            inputs[6],
            get(HOT_NEXT) & mask(32),
            get(HEIGHT_ONE),
            get(HEIGHT_TWO),
            code_index,
            low,
            low ^ 31,
            (low ^ 31).wrapping_shl(3),
            get(FETCHED),
            0,
            0,
            0,
            0,
            0,
            1,
            1,
            1,
            0,
        ]);
        let outputs = self
            .source
            .circuit
            .outputs
            .iter()
            .map(|operand| read(operand, &inputs, &source_results))
            .collect::<Result<_>>()?;
        Ok(Decoded {
            inputs,
            source_results,
            outputs,
        })
    }

    /// Preserve total source outputs for diagnostics, while reporting the
    /// packed-control boundary separately from the source admission guards.
    pub fn evaluate(&self, inputs: &[u64]) -> Result<PackedExecution> {
        if inputs.len() != 25 {
            return Err(witness_error("packed arithmetic raw input arity"));
        }
        let mut source_results = Vec::new();
        for instruction in &self.source.circuit.instructions {
            source_results.extend(instruction.operation.execute(inputs, &source_results)?);
        }
        let source_outputs = self
            .source
            .circuit
            .outputs
            .iter()
            .map(|operand| read(operand, inputs, &source_results))
            .collect::<Result<Vec<_>>>()?;
        let pins_hold = |words: &[u64], pins: &[usize]| {
            pins.iter()
                .all(|&pin| words[pin / 64] >> (pin % 64) & 1 == 0)
        };
        let source_admitted = pins_hold(inputs, &self.source.zero_inputs)
            && pins_hold(&source_outputs, &self.source.zero_outputs);
        let context_canonical =
            inputs[5] <= mask(32) && inputs[6] <= mask(11) && inputs[24] <= mask(21);
        let mut frame = vec![0; WITNESS_WORDS];
        frame[..5].copy_from_slice(&inputs[..5]);
        frame[HOT as usize] = (inputs[5] & mask(32))
            | ((inputs[6] & mask(11)) << 32)
            | ((inputs[24] & mask(21)) << 43);
        frame[CODE_SIZE as usize] = inputs[7];
        frame[CODE_WORDS as usize..TOP_WORDS as usize].copy_from_slice(&inputs[8..12]);
        frame[TOP_WORDS as usize..LOWER_WORDS as usize].copy_from_slice(&inputs[12..16]);
        frame[LOWER_WORDS as usize..TOP_TIME as usize].copy_from_slice(&inputs[16..20]);
        frame[TOP_TIME as usize..SUM_WORDS as usize].copy_from_slice(&inputs[20..23]);
        frame[SUM_WORDS as usize..CLOCK_NEXT as usize].copy_from_slice(&source_outputs[..4]);
        frame[CLOCK_NEXT as usize] = inputs[3].wrapping_add(1);
        frame[PC_NEXT as usize] = inputs[4].wrapping_add(1);
        frame[HOT_NEXT as usize] = frame[HOT as usize].wrapping_sub(HOT_CHARGE);
        frame[HEIGHT_ONE as usize] = source_outputs[7];
        frame[HEIGHT_TWO as usize] = source_outputs[9];
        frame[PC_LOW as usize] = inputs[4] & 31;
        frame[FETCHED as usize] = source_outputs[11];
        for index in 0..3 {
            frame[TIME_DIFFERENCES as usize + index] = inputs[20 + index].wrapping_sub(inputs[3]);
        }
        let sends = self
            .sends
            .iter()
            .map(|tuple| evaluate_tuple(tuple, &frame))
            .collect::<Result<_>>()?;
        let receives = self
            .receives
            .iter()
            .map(|tuple| evaluate_tuple(tuple, &frame))
            .collect::<Result<_>>()?;
        Ok(PackedExecution {
            frame,
            source_outputs,
            source_admitted,
            context_canonical,
            admitted: source_admitted && context_canonical,
            sends,
            receives,
        })
    }

    pub fn generate(&self, inputs: &[u64]) -> Result<PackedExecution> {
        let execution = self.evaluate(inputs)?;
        if !execution.admitted {
            return Err(witness_error("packed arithmetic admission/boundary failed"));
        }
        if !self.check_native_relations(&execution.frame)? {
            return Err(witness_error("packed arithmetic relation failed"));
        }
        let decoded = self.decode(&execution.frame)?;
        if decoded.outputs != execution.source_outputs {
            return Err(witness_error(
                "packed arithmetic logical projection mismatch",
            ));
        }
        Ok(execution)
    }

    pub fn check_native_relations(&self, frame: &[u64]) -> Result<bool> {
        if frame.len() != WITNESS_WORDS {
            return Err(witness_error("packed arithmetic frame arity"));
        }
        for call in &self.chiplets {
            let p = evaluate_tuple(&call.ports, frame)?;
            let holds = match call.signature {
                SignatureDescriptor::And64 => relations::and64_holds(p[0], p[1], p[2]),
                SignatureDescriptor::AddCarry64(layout) => {
                    relations::add64_holds(p[0], p[1], p[2], p[3], layout)
                }
                SignatureDescriptor::PendingWindow { words, width } => {
                    let count = usize::from(words);
                    window(&p[..count], p[count], u32::from(width)) == p[count + 1]
                }
                _ => return Err(invalid("unexpected packed arithmetic chiplet descriptor")),
            };
            if !holds {
                return Ok(false);
            }
        }
        Ok(true)
    }

    pub fn images(
        &self,
        mut bind: impl FnMut(&SignatureDescriptor) -> Result<ChipletId>,
    ) -> Result<ComponentImages> {
        if self
            .chiplets
            .iter()
            .any(|call| call.signature.pending_proof_lowering())
        {
            return Err(invalid("packed dynamic Window proof lowering is pending"));
        }
        let mut matrix = ComponentMatrix {
            witness_words: WITNESS_WORDS as u32,
            rows: vec![],
        };
        let mut invocations = vec![];
        for call in &self.chiplets {
            let chiplet = bind(&call.signature)?;
            let first = matrix.rows.len();
            matrix.rows.extend(call.ports.iter().cloned());
            invocations.push(Invocation {
                chiplet,
                image_rows: (first..matrix.rows.len()).map(|i| i as u32).collect(),
            });
        }
        matrix.validate()?;
        Ok(ComponentImages {
            matrix,
            invocations,
        })
    }

    pub fn subtract(&self) -> bool {
        self.subtract
    }

    pub fn public_description(&self) -> serde_json::Value {
        serde_json::json!({"lowering":"packedHotArithmetic-v1","source":self.source,
            "witnessWords":WITNESS_WORDS,"chipletCalls":self.chiplets.iter().map(call_description).collect::<Vec<_>>(),
            "sends":self.sends,"receives":self.receives})
    }
}

fn canonical_source(subtract: bool) -> NamedCircuit {
    fn input(word: usize) -> Operand {
        Operand::Input { word }
    }
    fn result(word: usize) -> Operand {
        Operand::Result { word }
    }
    fn c(value: u64) -> Operand {
        Operand::Constant { value }
    }
    fn not_flag(word: usize) -> Operand {
        Operand::Xor {
            left: Box::new(result(word)),
            right: Box::new(c(1)),
        }
    }
    fn inputs(first: usize, count: usize) -> Vec<Operand> {
        (first..first + count).map(input).collect()
    }
    let operations = vec![
        Operation::AddChain {
            left: inputs(12, 4),
            right: inputs(16, 4),
            subtract,
        },
        Operation::Add {
            left: input(3),
            right: c(1),
            width: 64,
        },
        Operation::Add {
            left: input(4),
            right: c(1),
            width: 64,
        },
        Operation::Slice {
            value: input(5),
            first: 0,
            width: 32,
        },
        Operation::Slice {
            value: input(6),
            first: 0,
            width: 11,
        },
        Operation::Subtract {
            left: result(6),
            right: c(3),
            width: 64,
        },
        Operation::Subtract {
            left: result(7),
            right: c(1),
            width: 64,
        },
        Operation::Subtract {
            left: result(7),
            right: c(2),
            width: 64,
        },
        Operation::ShiftRight {
            value: input(4),
            amount: 5,
        },
        Operation::Slice {
            value: input(4),
            first: 0,
            width: 5,
        },
        Operation::Subtract {
            left: c(31),
            right: result(12),
            width: 5,
        },
        Operation::ShiftLeft {
            value: result(13),
            amount: 3,
        },
        Operation::Window {
            words: inputs(8, 4),
            first: result(14),
            width: 8,
        },
        Operation::UnsignedLess {
            left: result(6),
            right: c(3),
        },
        Operation::UnsignedLess {
            left: result(7),
            right: c(2),
        },
        Operation::UnsignedLess {
            left: c(1024),
            right: result(7),
        },
        Operation::UnsignedLess {
            left: result(4),
            right: input(3),
        },
        Operation::UnsignedLess {
            left: result(5),
            right: input(4),
        },
        Operation::UnsignedLess {
            left: input(20),
            right: input(3),
        },
        Operation::UnsignedLess {
            left: input(21),
            right: input(3),
        },
        Operation::UnsignedLess {
            left: input(22),
            right: input(3),
        },
        Operation::UnsignedLess {
            left: input(3),
            right: c(1),
        },
    ];
    let mut offset = 0;
    let instructions = operations
        .into_iter()
        .map(|operation| {
            let result_start = offset;
            offset += operation.result_count();
            Instruction {
                operation,
                result_start,
            }
        })
        .collect();
    let outputs = vec![
        result(0),
        result(1),
        result(2),
        result(3),
        result(4),
        result(5),
        result(8),
        result(9),
        result(9),
        result(10),
        result(11),
        result(15),
        c(1),
        result(16),
        result(17),
        result(18),
        result(19),
        result(20),
        not_flag(21),
        not_flag(22),
        not_flag(23),
        result(24),
    ];
    fn ip(word: usize) -> PortWord {
        PortWord::Input { word }
    }
    fn op(word: usize) -> PortWord {
        PortWord::Output { word }
    }
    fn cp(word: u64) -> PortWord {
        PortWord::Constant { word }
    }
    fn ips(first: usize) -> Vec<PortWord> {
        (first..first + 4).map(ip).collect()
    }
    fn control(
        dispatch: PortWord,
        clock: PortWord,
        pc: PortWord,
        gas: PortWord,
        height: PortWord,
    ) -> Vec<PortWord> {
        vec![
            cp(2),
            dispatch,
            ip(0),
            clock,
            ip(1),
            ip(2),
            pc,
            gas,
            height,
            ip(7),
            ip(24),
        ]
    }
    fn memory(space: u64, index: PortWord, time: PortWord, values: Vec<PortWord>) -> Vec<PortWord> {
        let mut tuple = vec![
            cp(1),
            cp(space),
            ip(if space == 5 { 2 } else { 1 }),
            index,
            time,
        ];
        tuple.extend(values);
        tuple
    }
    let opcode = if subtract { 3 } else { 1 };
    NamedCircuit {
        schema_version: 1,
        name: if subtract {
            "opcode_SUB_0x03_variant_1"
        } else {
            "opcode_ADD_0x01_variant_1"
        }
        .into(),
        circuit: Netlist {
            input_words: 25,
            instructions,
            outputs,
        },
        zero_inputs: (0..53)
            .map(|i| i + 64 * 6 + 11)
            .chain((0..32).map(|i| i + 64 * 5 + 32))
            .collect(),
        zero_outputs: (0..64 * 9).map(|i| i + 64 * 13).collect(),
        receives: vec![
            control(cp(opcode), ip(3), ip(4), ip(5), ip(6)),
            memory(3, op(8), ip(20), ips(12)),
            memory(3, op(9), ip(21), ips(16)),
            memory(5, op(10), ip(22), ips(8)),
        ],
        sends: vec![
            control(op(11), op(4), op(5), op(6), op(7)),
            memory(3, op(8), ip(3), ips(12)),
            memory(3, op(9), ip(3), vec![op(0), op(1), op(2), op(3)]),
            memory(
                5,
                op(10),
                PortWord::Select {
                    selector: 12,
                    yes: Box::new(ip(3)),
                    no: Box::new(ip(22)),
                },
                ips(8),
            ),
        ],
        calls: vec![],
        returns: None,
    }
}
