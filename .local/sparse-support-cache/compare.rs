use rcs::{Verifier, programs::evm::{circuit,message_proof,message_witness::MessageWitness},verifier::{Profile,pack_frames}};
use serde_json::json;
use std::{path::PathBuf,time::Instant};
#[path="/home/codex/work/lean-agents/sparse-support-cache/examples/support/profile.rs"]
mod phase_profile;
fn rss()->Option<u64>{std::fs::read_to_string("/proc/self/status").ok()?.lines().find_map(|l|l.strip_prefix("VmHWM:").and_then(|s|s.split_whitespace().next()?.parse().ok()))}
fn main()->Result<(),Box<dyn std::error::Error>>{
 let args=std::env::args().skip(1).collect::<Vec<_>>();
 if args.len()!=4{return Err("SOURCE WITNESS OUTPUT_DIR ARM".into())}
 let out=PathBuf::from(&args[2]);std::fs::create_dir_all(&out)?;
 let start=Instant::now();let source=std::fs::read_to_string(&args[0])?;
 let(program,names)=circuit::compile(&source,0)?;drop(source);
 let compile_ms=start.elapsed().as_secs_f64()*1000.;
 let witness:MessageWitness=serde_json::from_slice(&std::fs::read(&args[1])?)?;
 let start=Instant::now();let prepared=message_proof::prepare(program,&names,witness)?;
 let lowered=Instant::now();let sparse=rcs::verifier::SparseProgram::from_rcs(prepared.bridge.source(),Profile::default())?;
 let lower_ms=lowered.elapsed().as_secs_f64()*1000.;let raw_entries=sparse.tensor.len();let raw_capacity=sparse.tensor.capacity();
 let setup=phase_profile::Profile::default();let guard=tracing::subscriber::set_default(setup.clone());let key_start=Instant::now();
 let key=if args[3]=="cached"{Verifier::from_sparse(sparse)?}else{
  let graph=tracing::info_span!("Matrix graph compilation").in_scope(||sparse.compile())?;
  tracing::info_span!("Matrix graph validation and identity").in_scope(||Verifier::new(graph))
 };
 let key_prepare_ms=key_start.elapsed().as_secs_f64()*1000.;drop(guard);
 let(header,packed)=pack_frames(key.program(),&prepared.frames,vec![])?;
 let prepare_ms=start.elapsed().as_secs_f64()*1000.;
 eprintln!("{}",json!({"stage":"prepared","arm":args[3],"compile_ms":compile_ms,"prepare_ms":prepare_ms,"packed_words":packed.len(),"tiles":header.tiles.len()}));
 let mut runs=Vec::new();let mut first=None;let mut equal=true;
 for label in ["cold","warm"]{
  let words=packed.clone();let phases=phase_profile::Profile::default();
  let guard=tracing::subscriber::set_default(phases.clone());
  let start=Instant::now();let proof=key.prove_owned(&prepared.statement,&header,words)?;
  let prove_ms=start.elapsed().as_secs_f64()*1000.;drop(guard);
  let start=Instant::now();let accepted=key.verify(&prepared.statement,&header,&proof);
  let verify_ms=start.elapsed().as_secs_f64()*1000.;assert!(accepted);
  if let Some(previous)=&first{equal=previous==&proof;}else{first=Some(proof.clone());}
  std::fs::write(out.join(format!("{label}-proof.bin")),&proof)?;
  let mut bad_claim=prepared.statement.clone();bad_claim.read_once[0][0]^=1;
  assert!(!key.verify(&bad_claim,&header,&proof));
  let mut bad_proof=proof.clone();bad_proof[0]^=1;assert!(!key.verify(&prepared.statement,&header,&bad_proof));
  let item=json!({"run":label,"accepted":accepted,"prove_ms":prove_ms,"verify_ms":verify_ms,"proof_bytes":proof.len(),"max_rss_kib":rss(),"phase_profile":phases.report()});
  eprintln!("{}",json!({"arm":args[3],"result":item}));runs.push(item);
 }
 let r=json!({"arm":args[3],"scope":"Same 896f305 success source+witness with seven empty appended hash helpers; fallback expansion versus trusted sparse constructor; one Verifier per arm, cold then warm; owned packed-buffer clone occurs outside prove timer; tracing enabled for all four proofs.","compile_ms":compile_ms,"prepare_ms":prepare_ms,"lower_ms":lower_ms,"key_prepare_ms":key_prepare_ms,"setup_profile":setup.report(),"raw_entries":raw_entries,"raw_capacity":raw_capacity,"same_proof_bytes_within_arm":equal,"runs":runs,"program_id":format!("{:?}",key.program_id()),"profile":Profile::default(),"protocol_version":rcs::PROTOCOL_VERSION,"log_inv_rate":message_proof::LOG_INV_RATE,"rayon_threads":rayon::current_num_threads(),"backend_threads":parallel::num_threads(),"rayon_num_threads_env":std::env::var("RAYON_NUM_THREADS").ok(),"input_bits":key.program().input_bits,"output_bits":key.program().output_bits,"tuple_words":key.program().tuple_words,"components":key.program().components.len(),"packed_words":packed.len(),"tiles":header.tiles.len(),"word_bits":header.word_bits,"source_visits":prepared.validation.total_visits,"keccak_permutations":prepared.validation.keccak_permutations,"wide_integer_products":prepared.validation.wide_integer_products,"max_rss_kib":rss()});
 std::fs::write(out.join("header.json"),serde_json::to_vec_pretty(&header)?)?;
 std::fs::write(out.join("statement.json"),serde_json::to_vec_pretty(&prepared.statement)?)?;
 std::fs::write(out.join("report.json"),serde_json::to_vec_pretty(&r)?)?;
 println!("{}",serde_json::to_string_pretty(&r)?);
 Ok(())
}
