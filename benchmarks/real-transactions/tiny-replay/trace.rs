//! The unchanged Scroll 5,224,657 transaction-one message, using canonical DSL bodies.
//! The original trace supplies only PC/opcode/gas. Operand values and history
//! timestamps below come from an independent scalar interpreter and one ledger.
use rcs::dsl::word::{Compiled, Execution, link::Boundary};
use serde_json::{Value, json};
use std::collections::BTreeMap;

pub type Outcome<T> = Result<T, Box<dyn std::error::Error>>;
pub type Word = [u64; 4];
pub type Frames = Vec<Vec<Vec<u64>>>;
type Key = (u64, u64, u64);
type Cell = (u64, Word);
type Inputs = BTreeMap<String, u64>;
const RUN: u64 = 3;
const FRAME: u64 = 5;
const CODE: u64 = 9;
const INPUT: u64 = 31;
const FIRST_CLOCK: u64 = 10;

pub struct Witness {
    pub frames: Frames,
    pub boundary: Boundary,
    pub steps: Vec<Value>,
    pub input_rows: Vec<Value>,
    pub first_mstore: (usize, usize),
    pub first_shr: (usize, usize),
    pub grow: (usize, usize),
    pub final_stack: Word,
    pub snapshot_boundary: Boundary,
    pub snapshot_frames: Frames,
}

fn assign(inputs: &mut Inputs, prefix: &str, word: Word) {
    for (limb, value) in word.into_iter().enumerate() {
        inputs.insert(format!("{prefix}_{limb}"), value);
    }
}
fn bytes(text: &str) -> Outcome<Vec<u8>> {
    let text = text.strip_prefix("0x").ok_or("hex prefix")?;
    if text.len() % 2 != 0 { return Err("odd hex byte count".into()); }
    (0..text.len()).step_by(2)
        .map(|i| Ok(u8::from_str_radix(&text[i..i + 2], 16)?)).collect()
}
fn code_word(bytes: &[u8]) -> Word {
    assert!(bytes.len() <= 32);
    let mut result = [0; 4];
    for (offset, &byte) in bytes.iter().enumerate() {
        result[3 - offset / 8] |= u64::from(byte) << (8 * (7 - offset % 8));
    }
    result
}
fn tuple(key: Key, cell: Cell) -> Vec<u64> {
    [vec![1, key.0, key.1, key.2, cell.0], cell.1.to_vec()].concat()
}
fn hot(gas: u64, height: usize, extent: u64) -> u64 {
    assert!(gas < (1 << 32) && height <= 1024 && extent < (1 << 21));
    gas | ((height as u64) << 32) | (extent << 43)
}
fn cell(cells: &BTreeMap<Key, Cell>, namespace: u64, owner: u64, index: u64) -> Cell {
    *cells.get(&(namespace, owner, index)).unwrap_or_else(|| panic!("undeclared cell {namespace}/{owner}/{index}"))
}
fn apply(execution: &Execution, cells: &mut BTreeMap<Key, Cell>) {
    for message in &execution.receives {
        if message[0] == 1 {
            assert_eq!(message.len(), 9);
            let key = (message[1], message[2], message[3]);
            assert_eq!(cells.get(&key), Some(&(message[4], message[5..9].try_into().unwrap())), "history read {message:?}");
        }
    }
    for message in &execution.sends {
        if message[0] == 1 {
            let key = (message[1], message[2], message[3]);
            assert!(cells.contains_key(&key), "undeclared write {message:?}");
            cells.insert(key, (message[4], message[5..9].try_into().unwrap()));
        }
    }
}
struct Builder<'a> {
    all: &'a [Compiled],
    directory: BTreeMap<String, usize>,
    frames: Frames,
    inputs: Vec<Value>,
    ledger: BTreeMap<Vec<u64>, i64>,
}
impl<'a> Builder<'a> {
    fn new(all: &'a [Compiled]) -> Self {
        Self { all, directory: all.iter().enumerate().map(|(i, c)| (c.source().name.clone(), i)).collect(),
            frames: vec![vec![]; all.len()], inputs: vec![], ledger: BTreeMap::new() }
    }
    fn add(&mut self, name: &str, inputs: Inputs) -> Outcome<(Execution, (usize, usize))> {
        let component = *self.directory.get(name).ok_or_else(|| format!("missing canonical body {name}"))?;
        let arguments = self.all[component].source().inputs.iter().map(|input|
            inputs.get(&input.name).copied().ok_or_else(|| format!("{name}: missing input {}", input.name)))
            .collect::<Result<Vec<_>, _>>()?;
        let execution = self.all[component].generate(&arguments)?;
        let position = (component, self.frames[component].len());
        self.frames[component].push(execution.frame.clone());
        for message in &execution.sends { *self.ledger.entry(message.clone()).or_default() += 1; }
        for message in &execution.receives { *self.ledger.entry(message.clone()).or_default() -= 1; }
        self.inputs.push(json!({"source": name, "inputs": inputs, "outputs": execution.outputs,
            "receives": execution.receives, "sends": execution.sends, "returns": execution.returns}));
        Ok((execution, position))
    }
}

pub fn generate(all: &[Compiled], vector: &Value) -> Outcome<Witness> {
    assert_eq!(vector["recorded_execution_gas"], 52);
    let source = &vector["source_execution_result"];
    let code = bytes(source["byteCode"].as_str().ok_or("bytecode")?)?;
    let calldata = bytes(vector["original_transaction"]["data"].as_str().ok_or("calldata")?)?;
    assert_eq!(code.len(), 74);
    assert_eq!(calldata, [0x63, 0x2a, 0x9a, 0x52]);
    let logs = source["structLogs"].as_array().ok_or("recorded structLogs")?;
    assert_eq!(logs.len(), 14);
    let mut cells = BTreeMap::new();
    for index in 0..2 { cells.insert((3, FRAME, index), (0, [0; 4])); }
    cells.insert((0, FRAME, 2), (0, [0; 4]));
    let mut padded = code.clone();
    padded.resize((code.len() / 32 + 2) * 32, 0);
    for (index, word) in padded.chunks_exact(32).enumerate() {
        cells.insert((5, CODE, index as u64), (0, code_word(word)));
    }
    cells.insert((2, INPUT, 0), (0, code_word(&calldata)));
    // The inactive next-word history cancels with itself; no fact is admitted for it.
    cells.insert((2, INPUT, 1), (0, [0; 4]));
    cells.insert((4, FRAME, 0x36), (0, [calldata.len() as u64, 0, 0, 0]));
    cells.insert((4, FRAME, 0x100), (0, [INPUT, 0, calldata.len() as u64, 2]));
    let initial = cells.clone();
    let mut builder = Builder::new(all);
    let mut stack = Vec::<Word>::new();
    let (mut pc, mut gas, mut extent) = (0usize, 52u64, 0u64);
    let initial_control = vec![2, code[0] as u64, RUN, FIRST_CLOCK, FRAME, CODE, 1, gas, code.len() as u64];
    let mut control = initial_control.clone();
    let mut steps = vec![];
    let mut first_mstore = None;
    let mut first_shr = None;
    let mut grow = None;
    let mut terminal = None;
    for (visit, log) in logs.iter().enumerate() {
        let clock = FIRST_CLOCK + visit as u64;
        let opcode = code[pc];
        assert_eq!(log["op"].as_str(), Some(match opcode {0x60=>"PUSH1",0x52=>"MSTORE",0x36=>"CALLDATASIZE",0x10=>"LT",0x57=>"JUMPI",0x35=>"CALLDATALOAD",0x1c=>"SHR",0x5b=>"JUMPDEST",0=>"STOP",_=>return Err("unexpected recorded opcode".into())}));
        let height = stack.len();
        assert_eq!(log["pc"].as_u64(), Some(pc as u64));
        assert_eq!(log["gas"].as_u64(), Some(gas));
        assert_eq!(log["depth"], 1);
        assert_eq!(control, vec![2, opcode as u64, RUN, clock, FRAME, CODE, pc as u64 + 1, hot(gas,height,extent), code.len() as u64]);
        let mut inputs = Inputs::from_iter([("run", RUN), ("frame", FRAME), ("code", CODE),
            ("clock", clock), ("pc", pc as u64 + 1), ("hot", hot(gas,height,extent)),
            ("code_size", code.len() as u64), ("source_opcode", opcode as u64)]
            .map(|(name, value)| (name.into(), value)));
        let next_byte = pc + 1;
        let mut ordinary_code = true;
        let name = match opcode {
            0x60 => {
                let (time, value) = cell(&cells, 3, FRAME, height as u64);
                assign(&mut inputs, "stack_destination", value);
                inputs.insert("destination_time".into(), time);
                for (prefix,index,time_name) in [("code_first",next_byte/32,"first_time"),("code_second",next_byte/32+1,"second_time")] {
                    let (time,value) = cell(&cells, 5, CODE, index as u64);
                    assign(&mut inputs,prefix,value); inputs.insert(time_name.into(),time);
                }
                ordinary_code = false;
                format!("opcode_family_PUSH1_0x60_to_PUSH32_0x7F_alignment_{}",next_byte%32/8)
            }
            0x52 | 0x10 | 0x1c => {
                for (prefix,time_name,index) in [("stack_top","top_time",height-1),("stack_lower","lower_time",height-2)] {
                    let (time,value)=cell(&cells,3,FRAME,index as u64);
                    assign(&mut inputs,prefix,value); inputs.insert(time_name.into(),time);
                }
                match opcode {
                    0x52 => {
                        let address=stack[height-1][0];
                        assert_eq!(address,64); assert_eq!(extent,0);
                        let (time,value)=cell(&cells,0,FRAME,address/32);
                        assign(&mut inputs,"memory_first",value);
                        inputs.insert("memory_first_time".into(),time);
                        inputs.insert("expanded_gas".into(),34);
                        "opcode_MSTORE_0x52_aligned_grow".into()
                    }
                    0x10 => "opcode_LT_0x10_variant_1".into(),
                    _ => "opcode_SHR_0x1C_words_3".into(),
                }
            }
            0x36 => {
                let (time,value)=cell(&cells,3,FRAME,height as u64);
                assign(&mut inputs,"stack_destination",value);inputs.insert("destination_time".into(),time);
                let (time,value)=cell(&cells,4,FRAME,0x36);
                assign(&mut inputs,"field_value",value);inputs.insert("field_time".into(),time);
                "opcode_family_ADDRESS_0x30__ORIGIN_0x32__CALLER_0x33__CALLVALUE_0x34__CALLDATASIZE_0x36__GASPRICE_0x3A__RETURNDATASIZE_0x3D__COINBASE_0x41__TIMESTAMP_0x42__NUMBER_0x43__PREVRANDAO_0x44__GASLIMIT_0x45__CHAINID_0x46__BASEFEE_0x48__BLOBBASEFEE_0x4A_variant_1".into()
            }
            0x57 => {
                ordinary_code=false;
                for (prefix,time_name,index) in [("stack_target","top_time",height-1),("stack_condition","condition_time",height-2)] {
                    let (time,value)=cell(&cells,3,FRAME,index as u64);
                    assign(&mut inputs,prefix,value);inputs.insert(time_name.into(),time);
                }
                assert_eq!(stack[height-2],[0;4]);
                let (time,value)=cell(&cells,5,CODE,(next_byte/32) as u64);
                assign(&mut inputs,"code_word",value);inputs.insert("code_time".into(),time);
                "opcode_JUMPI_0x57_variant_1".into()
            }
            0x35 => {
                let (time,value)=cell(&cells,3,FRAME,height as u64-1);
                assign(&mut inputs,"stack_top",value);inputs.insert("top_time".into(),time);
                assert_eq!(value,[0;4]);
                let (time,descriptor)=cell(&cells,4,FRAME,0x100);
                for (name,value) in ["slice_owner","slice_base","slice_length","slice_space"].into_iter().zip(descriptor) {inputs.insert(name.into(),value);}
                inputs.insert("descriptor_time".into(),time);
                for (prefix,time_name,index) in [("source_first","first_time",0),("source_second","second_time",1)] {
                    let (time,value)=cell(&cells,2,INPUT,index);
                    assign(&mut inputs,prefix,value);inputs.insert(time_name.into(),time);
                }
                "opcode_CALLDATALOAD_0x35_alignment_0".into()
            }
            0x5b => "opcode_JUMPDEST_0x5B_variant_1".into(),
            0x00 => {ordinary_code=false;"opcode_STOP_0x00_variant_1".into()},
            _ => return Err(format!("unsupported actual opcode {opcode:#x}").into()),
        };
        if ordinary_code {
            let (time,value)=cell(&cells,5,CODE,(next_byte/32) as u64);
            assign(&mut inputs,"code_word",value);inputs.insert("code_time".into(),time);
        }
        let (execution,position)=builder.add(&name,inputs)?;
        assert_eq!(execution.receives.iter().filter(|tuple|tuple[0]==2).collect::<Vec<_>>(),vec![&control]);
        apply(&execution,&mut cells);
        if opcode==0x52 {
            first_mstore=Some(position);
            assert_eq!(execution.calls.len(),1);
            let call=&execution.calls[0];
            assert_eq!(call.callee,"memory_expand");
            assert_eq!(call.arguments,[43,0,64,0,0,0,32,0,0,0]);
            assert_eq!(call.results,[34,3]);
            let mut helper=Inputs::from_iter([("gas".into(),43),("old_extent".into(),0)]);
            assign(&mut helper,"offset",[64,0,0,0]);assign(&mut helper,"count",[32,0,0,0]);
            let (helper_execution,position)=builder.add("memory_grow",helper)?;
            assert_eq!(helper_execution.returns,call.results);
            assert!(helper_execution.calls.is_empty());
            grow=Some(position);
        } else {assert!(execution.calls.is_empty());}
        if opcode==0x1c {first_shr=Some(position);}
        let cost=match opcode {0x60|0x10|0x35|0x1c=>3,0x52=>12,0x36=>2,0x57=>10,0x5b=>1,0=>0,_=>unreachable!()};
        assert_eq!(log["gasCost"].as_u64(),Some(cost));
        gas=gas.checked_sub(cost).ok_or("out of gas")?;
        let mut successor=next_byte;
        match opcode {
            0x60=>{stack.push([code[next_byte] as u64,0,0,0]);successor+=1;}
            0x52=>{assert_eq!(stack.pop().unwrap(),[64,0,0,0]);assert_eq!(stack.pop().unwrap(),[128,0,0,0]);extent=3;assert_eq!(cell(&cells,0,FRAME,2),(clock,[128,0,0,0]));}
            0x36=>stack.push([calldata.len() as u64,0,0,0]),
            0x10=>{let top=stack.pop().unwrap();let lower=stack.pop().unwrap();stack.push([u64::from(top.iter().rev().cmp(lower.iter().rev()).is_lt()),0,0,0]);}
            0x57=>{assert_eq!(stack.pop().unwrap(),[18,0,0,0]);assert_eq!(stack.pop().unwrap(),[0;4]);}
            0x35=>{assert_eq!(stack.pop().unwrap(),[0;4]);stack.push(code_word(&calldata));}
            0x1c=>{assert_eq!(stack.pop().unwrap(),[224,0,0,0]);let value=stack.pop().unwrap();assert_eq!(value,code_word(&calldata));stack.push([value[3]>>32,0,0,0]);}
            0x5b=>{},
            0=>{},
            _=>unreachable!(),
        }
        for (index,&value) in stack.iter().enumerate() {assert_eq!(cell(&cells,3,FRAME,index as u64).1,value,"independent operand result at {pc}");}
        steps.push(json!({"recorded_step":visit,"clock":clock,"pc":pc,"opcode":format!("0x{opcode:02X}"),"recorded_mnemonic":log["op"],"source":name,
            "gas_before":gas+cost,"gas_after":gas,"height_after":stack.len(),"paid_extent_after":extent,"stack_after":stack}));
        if opcode==0 {
            let halt=vec![16,RUN,FRAME,clock,0,gas,0,0,0];
            assert_eq!(execution.sends,vec![halt.clone()]);terminal=Some(halt);break;
        }
        pc=successor;
        control=vec![2,code[pc] as u64,RUN,clock+1,FRAME,CODE,pc as u64+1,hot(gas,stack.len(),extent),code.len() as u64];
        assert_eq!(execution.sends.iter().filter(|tuple|tuple[0]==2).collect::<Vec<_>>(),vec![&control]);
    }
    assert_eq!(steps.len(),14);assert_eq!(gas,0);assert_eq!(extent,3);assert_eq!(stack,vec![[0x632a9a52,0,0,0]]);
    let mut boundary=Boundary::default();
    boundary.resources.sends.push(initial_control);boundary.resources.receives.push(terminal.ok_or("no halt")?);
    // Explicit authenticated-code and initialized-message-frame endpoints.
    for (&key,&value) in &initial {
        if key.0==5 || key.0==4 {boundary.resources.sends.push(tuple(key,value));boundary.resources.receives.push(tuple(key,cells[&key]));}
    }
    // Sparse zero stack/RAM providers close histories, rather than admitting final values as initial advice.
    for (namespace,keys,limit) in [(3,vec![0,1],1024),(0,vec![2],3)] {
        let mut cursor=0;
        for key in keys {
            let (time,value)=cells[&(namespace,FRAME,key)];
            let mut inputs=Inputs::from_iter([("run".into(),RUN),("owner".into(),FRAME),("cursor".into(),cursor),
                ("word_limit".into(),limit),("final_clock".into(),23),("namespace".into(),namespace),("key_0".into(),key),("final_time_0".into(),time)]);
            assign(&mut inputs,"final_value_0",value);
            builder.add("declare_scratch_1",inputs)?;cursor=key+1;
        }
        builder.add("declare_scratch_anchor",Inputs::from_iter([("run".into(),RUN),("owner".into(),FRAME),("final_cursor".into(),cursor),
            ("word_limit".into(),limit),("final_clock".into(),23),("namespace".into(),namespace)]))?;
        boundary.resources.sends.push(vec![5,namespace,RUN,FRAME,limit,23]);
    }
    let (input_time,input_value)=cells[&(2,INPUT,0)];
    let mut inputs=Inputs::from_iter([("run".into(),RUN),("input_owner".into(),INPUT),("cursor".into(),0),
        ("word_limit".into(),1),("final_clock".into(),23),("key_0".into(),0),("final_time_0".into(),input_time)]);
    assign(&mut inputs,"data_0",input_value);builder.add("declare_immutable_input_1",inputs)?;
    builder.add("declare_immutable_input_anchor",Inputs::from_iter([("run".into(),RUN),("input_owner".into(),INPUT),
        ("final_cursor".into(),1),("word_limit".into(),1),("final_clock".into(),23)]))?;
    boundary.resources.sends.push(vec![110,RUN,INPUT,1,23]);
    boundary.resources.sends.push([vec![101,2,RUN,INPUT,0],code_word(&calldata).to_vec()].concat());
    // A second statement exposes the exact initial/final scratch snapshots,
    // replacing only the scratch declaration visits and their demand tokens.
    let mut snapshot_boundary=boundary.clone();
    snapshot_boundary.resources.sends.retain(|tuple| tuple[0]!=5);
    for key in [(3,FRAME,0),(3,FRAME,1),(0,FRAME,2)] {
        assert_eq!(cells[&key].0,if key.0==0 {12}else{21});
        snapshot_boundary.resources.sends.push(tuple(key,initial[&key]));
        snapshot_boundary.resources.receives.push(tuple(key,cells[&key]));
    }
    let mut snapshot_frames=builder.frames.clone();
    for (index,component) in all.iter().enumerate() {
        if component.source().name.starts_with("declare_scratch_") {snapshot_frames[index].clear();}
    }
    for message in &boundary.resources.sends {*builder.ledger.entry(message.clone()).or_default()+=1;}
    for message in &boundary.resources.receives {*builder.ledger.entry(message.clone()).or_default()-=1;}
    builder.ledger.retain(|_,count|*count!=0);
    assert!(builder.ledger.is_empty(),"unmatched actual resource tuples: {:?}",builder.ledger);
    Ok(Witness{frames:builder.frames,boundary,steps,input_rows:builder.inputs,first_mstore:first_mstore.unwrap(),
        first_shr:first_shr.unwrap(),grow:grow.unwrap(),final_stack:stack[0],snapshot_boundary,snapshot_frames})
}
