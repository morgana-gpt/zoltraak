//! Focused actual-source cost/ABI and conditional native-fragment gate.
//! No proof, message admission or secp authority is manufactured here.
mod ecrecover_wire_map;
use rcs::description::{Component, Relation};
use rcs::programs::evm::{circuit, ecrecover, message_proof::MessageProofBridge, restricted_shanghai};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use std::{fs, path::{Path, PathBuf}};

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Input { path: PathBuf, sha256: String }
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Request {
    original: Input,
    restricted: Input,
    worker: Input,
    host_receipts: Input,
}
fn sha(bytes: &[u8]) -> String { format!("{:x}", Sha256::digest(bytes)) }
fn read(input: &Input) -> Vec<u8> {
    let bytes=fs::read(&input.path).unwrap();
    assert_eq!(sha(&bytes),input.sha256,"input hash mismatch: {}",input.path.display());
    bytes
}
fn save(path: &Path, value: &impl Serialize) {
    fs::write(path,serde_json::to_vec_pretty(value).unwrap()).unwrap();
}

#[derive(Default, Serialize)]
struct Cost {
    witness_words:u64,
    boolean_rows:u64,
    boolean_support_span:u64,
    boolean_coefficient_terms:u64,
    boolean_nonzero_constants:u64,
    native_rows:u64,
    tuple_words:u64,
    keccak_components:u64,
    mul256_components:u64,
}
impl Cost {
    fn component(component: &Component) -> Self {
        let mut cost=Self {witness_words:u64::from(component.witness_words),
            tuple_words:component.left.iter().chain(&component.right).map(|p|p.len() as u64).sum(),
            ..Self::default()};
        if let Some(layer)=component.local_r1cs() {
            assert_eq!(layer.left.len(),layer.right.len());
            assert_eq!(layer.left.len(),layer.add.len());
            cost.boolean_rows=layer.left.len() as u64;
            for (index,((a,b),c)) in layer.left.iter().zip(&layer.right).zip(&layer.add).enumerate() {
                if [a,b,c].iter().any(|v|v.constant||!v.terms.is_empty()) {
                    cost.boolean_support_span=index as u64+1;
                }
                cost.boolean_coefficient_terms += [a,b,c].iter().map(|v|v.terms.len() as u64).sum::<u64>();
                cost.boolean_nonzero_constants += [a,b,c].iter().filter(|v|v.constant).count() as u64;
            }
        }
        match &component.relation {
            Relation::MixedR1cs {rows,..}|Relation::FieldR1cs {rows}=>cost.native_rows=rows.len() as u64,
            Relation::Keccak=>cost.keccak_components=1,
            Relation::Mul256=>cost.mul256_components=1,
            Relation::R1cs {..}=>{},
        }
        cost
    }
    fn add(&mut self,other: &Self) {
        self.witness_words+=other.witness_words;
        self.boolean_rows+=other.boolean_rows;
        self.boolean_support_span+=other.boolean_support_span;
        self.boolean_coefficient_terms+=other.boolean_coefficient_terms;
        self.boolean_nonzero_constants+=other.boolean_nonzero_constants;
        self.native_rows+=other.native_rows;
        self.tuple_words+=other.tuple_words;
        self.keccak_components+=other.keccak_components;
        self.mul256_components+=other.mul256_components;
    }
}
fn decode_hex(s: &str) -> Vec<u8> {
    let s=s.strip_prefix("0x").unwrap();assert_eq!(s.len()%2,0);
    (0..s.len()).step_by(2).map(|i|u8::from_str_radix(&s[i..i+2],16).unwrap()).collect()
}
fn words<const N:usize>(bytes: &[u8]) -> [u64;N] {
    assert_eq!(bytes.len(),8*N);assert_eq!(N%4,0);
    let mut out=[0;N];
    for (chunk,limbs) in bytes.chunks_exact(32).zip(out.chunks_exact_mut(4)) {
        for (b,limb) in chunk.chunks_exact(8).zip(limbs.iter_mut().rev()) {
            *limb=u64::from_be_bytes(b.try_into().unwrap());
        }
    }
    out
}

fn main() {
    let args:Vec<_>=std::env::args_os().collect();assert_eq!(args.len(),3,"REQUEST_JSON FRESH_OUT");
    let request:Request=serde_json::from_slice(&fs::read(&args[1]).unwrap()).unwrap();
    let out=PathBuf::from(&args[2]);fs::create_dir(&out).unwrap();
    let original=read(&request.original);let restricted=read(&request.restricted);
    let worker=read(&request.worker);let host=read(&request.host_receipts);
    assert_eq!(request.original.sha256,"7dd86804831ca265f138887c5f2a6eef1f47fa3df113664c7c4bf2f0990a19bd");
    assert_eq!(request.worker.sha256,"c56dc2f691db74c406133ccf0dc8a92bf71b1d5b081e48cc0e3e53a625dce7ff");
    assert_eq!(request.host_receipts.sha256,"5c496f7f628aac89fe16aa615f3fb6b7bb25df485d827a7525754b6e75fb6107");
    ecrecover_wire_map::raw_prefix(&original,&restricted);
    let (old_program,names)=circuit::compile(std::str::from_utf8(&original).unwrap(),0).unwrap();
    let old=&old_program.source;
    drop(original);
    let (program,new_names)=circuit::compile_with_appended_workers(
        std::str::from_utf8(&restricted).unwrap(),0,std::str::from_utf8(&worker).unwrap()).unwrap();
    drop(restricted);drop(worker);
    assert_eq!(old.components.len(),897);assert_eq!(program.source.components.len(),898);
    assert_eq!(names.as_slice(),&new_names[..897]);
    assert_eq!(new_names[897],ecrecover::SUCCESS_COMPONENT);
    let mut baseline=Cost::default();let mut guarded=Cost::default();let mut rows=vec![];let mut mappings=vec![];
    for (id,(a,b)) in old.components.iter().zip(&program.source.components).enumerate() {
        if id>=855 {assert_eq!(a,b,"original Rust tail changed: {id}");}
        mappings.push(ecrecover_wire_map::compare(id,a,b));
        let before=Cost::component(a);let after=Cost::component(b);
        baseline.add(&before);guarded.add(&after);
        rows.push(json!({"id":id,"name":names[id],"before":before,"after":after,
            "before_component_sha256":sha(&serde_json::to_vec(a).unwrap()),
            "after_component_sha256":sha(&serde_json::to_vec(b).unwrap())}));
    }
    let tail=restricted_shanghai::audit_rust_tail(&program.source,&new_names).unwrap();
    let paired_controls=ecrecover_wire_map::paired_kernel_controls(&old_program,&program,&mappings);
    assert_eq!(paired_controls,1710);
    save(&out.join("wire-correspondence.json"),&json!({"scope":"Whole original-row and port equation correspondence; additional off-domain paired kernel controls are not valid EVM traces",
        "raw_original_gates_outputs_ports_calls_returns_checked":true,
        "mapping_class":"Strictly monotone injective word map preserving within-word bit offsets; forced propagation then bounded deterministic certificate search; complete row-multiset and port verification is authoritative",
        "paired_kernel_controls":paired_controls,"components":mappings}));
    let worker_cost=Cost::component(&program.source.components[897]);
    let delta=json!({"witness_words":guarded.witness_words as i64-baseline.witness_words as i64,
        "boolean_rows":guarded.boolean_rows as i64-baseline.boolean_rows as i64,
        "boolean_support_span":guarded.boolean_support_span as i64-baseline.boolean_support_span as i64,
        "boolean_coefficient_terms":guarded.boolean_coefficient_terms as i64-baseline.boolean_coefficient_terms as i64,
        "boolean_nonzero_constants":guarded.boolean_nonzero_constants as i64-baseline.boolean_nonzero_constants as i64});
    save(&out.join("compiled-costs.json"),&json!({"scope":"Actual compiled source geometry; not execution or timing",
        "original_897":baseline,"restricted_original_897":guarded,"appended_worker":worker_cost,
        "restricted_minus_original_897":delta,
        "unchanged_42_rust_tail":tail,"components":rows}));
    let host:Vec<Value>=serde_json::from_slice(&host).unwrap();assert_eq!(host.len(),2);
    let mut receipts=vec![];let mut forged=vec![];let mut fragments=vec![];
    for (index,record) in host.iter().enumerate() {
        let tx=record["transaction_index"].as_u64().unwrap();assert_eq!(tx,[16,22][index]);
        assert_eq!(record["code_address"].as_str().unwrap(),"0x0000000000000000000000000000000000000001");
        assert_eq!(record["scheme"].as_str().unwrap(),"StaticCall");
        assert_eq!(record["gas_limit"].as_u64().unwrap(),3000);
        assert_eq!(record["gas_remaining"].as_u64().unwrap(),0);
        let input=decode_hex(record["input"].as_str().unwrap());
        let output=decode_hex(record["output"].as_str().unwrap());
        // Bytes are actual host receipts. Owners/clocks below are explicit
        // conditional fragment context, not claimed real message-WG metadata.
        let job=ecrecover::EcrecoverSuccessJob {run:18_884_864,child:1000+tx,
            start_clock:100+100*index as u64,gas_in:3000,source_owner:2000+tx,source_offset:0,
            descriptor_previous_clock:0,output_previous_clock:0,input_words:words(&input),
            input_previous_clocks:[0;4],output_words:words(&output)};
        let execution=ecrecover::execute(&program,&new_names,job.clone()).unwrap();
        assert_eq!(execution.report.receipt.input_bytes().as_slice(),input.as_slice());
        assert_eq!(execution.report.receipt.output_bytes().as_slice(),output.as_slice());
        save(&out.join(format!("fragment-tx{tx}.json")),&execution.report);
        receipts.push(execution.report.receipt);
        // A changed, locally valid output must be rejected by the outer
        // cryptographic check. Local transport is intentionally not secp.
        let mut bad=job.clone();bad.output_words[0]^=1;
        let false_local=ecrecover::execute(&program,&new_names,bad).unwrap();
        forged.push(false_local.report.receipt);
        let mut bad=job.clone();bad.gas_in=2999;
        assert!(ecrecover::execute(&program,&new_names,bad).is_err());
        let mut bad=job.clone();bad.input_previous_clocks[0]=bad.start_clock;
        assert!(ecrecover::execute(&program,&new_names,bad).is_err());
        let mut bad=job.clone();bad.output_words[3]=1;
        assert!(ecrecover::execute(&program,&new_names,bad).is_err());
        fragments.push(json!({"transaction_index":tx,"actual_bytes_conditional_context":true,
            "locally_valid":true,"expected_pending_outer_checks":1,
            "locally_valid_forged_output_persisted":true,"gas_clock_padding_negatives_rejected":3}));
    }
    // This constructor performs the fixed receipt header, no-private-consumer,
    // full first-tag collision and public read-once separation audit.
    let bridge=MessageProofBridge::new(program.source).unwrap();
    assert!(bridge.transport_names().any(|name|name=="native_receipt_v1"));
    save(&out.join("native-receipts.json"),&receipts);
    save(&out.join("forged-output-receipts.json"),&forged);
    save(&out.join("report.json"),&json!({"scope":"Compiled geometry and locally valid owned fragments only; outer secp and complete message proof remain mandatory",
        "original_components":897,"restricted_components":898,"bridge_receipt_tag_audit_passed":true,
        "complete_original_equation_mapping_checked":true,"paired_kernel_resource_tuple_controls":paired_controls,
        "bridge_components":bridge.source().components.len(),"fragments":fragments,
        "cryptographic_checks_executed_here":false,"proofs_executed_here":false}));
    println!("PASS: compiled geometry, 42-tail, receipt tag audit and two conditional local fragments; outer checker still required");
}
