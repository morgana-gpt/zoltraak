//! Actual zero-elision/local reduction and shared full-prover 64-pack pilot.
//! No backend rebuild, retained-zero substitution or per-component transcript sum.
#[path = "../common-layer-profile/support/profile.rs"]
mod trace_profile;
use primitives::transcript::ProverState;
use rcs::{Digest,Statement,Verifier,dsl::{Builder,Program as DslProgram},
    verifier::{BooleanBackend,Profile,pack_frames,axis_bench::quadratic::Prepared}};
use serde_json::{Value,json};
use std::{path::PathBuf,time::Instant};
type Outcome<T>=Result<T,Box<dyn std::error::Error>>;
type Frames=Vec<Vec<Vec<u64>>>;
const NONCE:u64=0xa44f0b7721061cee;
fn ms(start:Instant)->f64{start.elapsed().as_secs_f64()*1000.}
fn definition(rows:usize)->rcs::dsl::Definition{
    let words=if rows==1{1}else{rows/64};let mut b=Builder::new(3*words);
    for row in 0..rows{let word=row/64;let bit=(row%64)as u8;
        b.assert_bit_product(b.input(3*word).bit(bit),b.input(3*word+1).bit(bit),b.input(3*word+2).bit(bit));}
    b.finish_permutation(&[])
}
fn source(rows:usize,components:usize)->Outcome<rcs::Program>{
    let mut definitions=(0..components).map(|_|definition(rows)).collect::<Vec<_>>();
    definitions.push(Builder::new(1).finish(&[]).word_frame());
    Ok(DslProgram::compile(components as u32,definitions)?.source)
}
fn witness(rows:usize,components:usize,count:usize,live:bool)->Frames{
    let width=3*if rows==1{1}else{rows/64};let mut frames=vec![vec![vec![0;width];count];components];
    if live{for component in &mut frames{component[0].fill(if rows==1{1}else{u64::MAX});}}
    frames.push(vec![vec![NONCE]]);frames
}
fn contexts(rows:usize,count:usize,pattern:u8,salt:u64)->(Digest,Digest){
    let mut bytes=[0x61;32];bytes[..8].copy_from_slice(&(rows as u64).to_le_bytes());
    bytes[8..16].copy_from_slice(&(count as u64).to_le_bytes());bytes[16]=pattern;
    bytes[24..].copy_from_slice(&salt.to_le_bytes());(Digest([0x57;32]),Digest(bytes))
}
fn inspect(layer:&rcs::description::Layer,frames:&[Vec<u64>])->Value{
    let mut nonzero=0;let mut ones=[0u64;3];let mut packs=vec![];
    for row in 0..layer.left.len(){let mut packed=[0u64;3];
        for(port,forms)in[&layer.left,&layer.right,&layer.add].into_iter().enumerate(){
            for(instance,frame)in frames.iter().enumerate(){let form=&forms[row];
                let bit=form.terms.iter().fold(form.constant,|value,&column|value^((frame[column as usize/64]>>(column%64))&1!=0));
                packed[port]|=u64::from(bit)<<instance;
            }
            ones[port]+=u64::from(packed[port].count_ones());
        }
        if packed!=[0;3]{nonzero+=1;}
        if packs.len()<2{packs.push(packed);}
    }
    json!({"logical_source_instances":frames.len(),"padded_instance_cube":64,"allocated_row_packs":layer.left.len(),
        "abc_bytes":24*layer.left.len(),"kept_row_packs":nonzero,"abc_one_bits":ones,"first_two_abc_packs":packs,
        "all_abc_zero":nonzero==0,"zero_rows_elided_before_message_fold":true})
}
fn local(out:&PathBuf,smoke:bool)->Outcome<Value>{
    let mut reports=vec![];
    for rows in if smoke{vec![1,64]}else{vec![1,64,1024,4096]}{
        let program=source(rows,1)?;let layer=program.components[0].local_r1cs().unwrap();
        assert_eq!(layer.left.len(),rows);assert!([&layer.left,&layer.right,&layer.add].iter().all(|forms|forms.iter().all(|form|!form.constant)));
        let affine_layer=rcs::description::Layer{
            left:(0..rows).map(|_|rcs::description::AffineBit::constant(true)).collect(),
            right:(0..rows).map(|row|rcs::description::AffineBit::wire((row%64)as u32)).collect(),
            add:(0..rows).map(|row|rcs::description::AffineBit::wire((row%64)as u32)).collect()};
        for count in [1,64]{for pattern in 0..3u8{
            let label=match pattern{0=>"all_zero",1=>"one_live_lane_63_zero",_=>"affine_zero_witness"};
            let active_layer=if pattern==2{&affine_layer}else{layer};
            let started=Instant::now();let frames=if pattern==2{vec![vec![vec![0];count]]}else{witness(rows,1,count,pattern==1)};let witness_ms=ms(started);
            let observed=inspect(active_layer,&frames[0]);assert_eq!(observed["kept_row_packs"],json!(if pattern==0{0}else{rows}));
            if pattern==1{assert_eq!(observed["first_two_abc_packs"][0],json!([1,1,1]));}
            if pattern==2{assert_eq!(observed["first_two_abc_packs"][0],json!([if count==1{1}else{u64::MAX},0,0]));}
            let started=Instant::now();let prepared=Prepared::new(active_layer,&frames[0],true)?;let prepare_ms=ms(started);
            let mut samples=vec![];let mut retained=None;
            for salt in 0..if smoke{2}else{5}{
                let(iv,context)=contexts(rows,count,pattern,salt);let started=Instant::now();
                let mut ps=ProverState::new(iv.words(),context.words());let transcript_init_ms=ms(started);
                let started=Instant::now();let claim=prepared.prove(&mut ps)?;let prove_ms=ms(started);
                let proof=ps.into_proof();let started=Instant::now();let read=prepared.read(&proof,iv,context)?;let verify_ms=ms(started);
                assert_eq!(read,claim);let started=Instant::now();assert_eq!(prepared.evaluate_endpoint(&read)?,read.value);let endpoint_oracle_ms=ms(started);
                if salt==1{std::fs::write(out.join(format!("local-r{rows}-n{count}-{label}.proof")),&proof)?;retained=Some(proof.clone());}
                samples.push(json!({"salt":salt,"warmup":salt==0,"transcript_init_ms":transcript_init_ms,"complete_local_reduction_ms":prove_ms,
                    "read_ms":verify_ms,"known_abc_endpoint_oracle_ms":endpoint_oracle_ms,"proof_bytes":proof.len(),"accepted":true,"unsubscribed":true}));
            }
            let(iv,context)=contexts(rows,count,pattern,1);let mut ps=ProverState::new(iv.words(),context.words());
            let trace=trace_profile::Profile::default();let started=Instant::now();
            let claim=tracing::subscriber::with_default(trace.clone(),||prepared.prove(&mut ps))?;let diagnostic_ms=ms(started);
            let proof=ps.into_proof();assert_eq!(proof,retained.unwrap());let read=prepared.read(&proof,iv,context)?;
            assert_eq!(claim,read);assert_eq!(prepared.evaluate_endpoint(&read)?,read.value);
            reports.push(json!({"rows":rows,"count":count,"pattern":label,
                "witness_ms":witness_ms,"production_prepare_ms":prepare_ms,"production_prepare":prepared.preparation,"abc":observed,"samples":samples,
                "diagnostic":{"salt":1,"traced_not_in_primary_medians":true,"complete_local_reduction_ms":diagnostic_ms,
                    "proof_byte_identical":true,"accepted":true,"spans":trace.report(),"span_paths":trace.tree_report()},
                "scope":"conditional production local reduction plus known-data endpoint; no PCS or commitment; all-zero rows follow production elision"}));
        }}
    }
    // A zero witness with an affine constant is not a zero ABC pack.
    let affine=rcs::description::Layer{left:vec![rcs::description::AffineBit::constant(true)],
        right:vec![rcs::description::AffineBit::wire(0)],add:vec![rcs::description::AffineBit::wire(0)]};
    let affine_controls=[1,64].into_iter().map(|count|inspect(&affine,&vec![vec![0];count])).collect::<Vec<_>>();
    assert_eq!(affine_controls[0]["first_two_abc_packs"][0],json!([1,0,0]));
    assert_eq!(affine_controls[1]["first_two_abc_packs"][0],json!([u64::MAX,0,0]));
    Ok(json!({"reports":reports,"affine_zero_witness_controls":affine_controls,"forced_retained_zero_kernel_measured":false,
        "standalone_local_total_must_not_be_multiplied_by_components":true}))
}
fn full(out:&PathBuf,smoke:bool)->Outcome<Value>{
    let mut reports=vec![];
    for(rows,components)in if smoke{vec![(64,1)]}else{vec![(64,1),(64,8),(64,64),(1024,1),(1024,8),(4096,1),(4096,8)]}{
        let started=Instant::now();let program=source(rows,components)?;let source_ms=ms(started);
        let started=Instant::now();let source_bytes=serde_json::to_vec(&program)?.len();let source_serialize_ms=ms(started);
        let started=Instant::now();let key=Verifier::from_rcs(&program,Profile{boolean:BooleanBackend::Rs64,..Default::default()})?;let key_ms=ms(started);
        let started=Instant::now();let key_bytes=serde_json::to_vec(key.program())?.len();let key_serialize_ms=ms(started);
        for count in [1,64]{for live in [false,true]{
            let started=Instant::now();let frames=witness(rows,components,count,live);let witness_ms=ms(started);
            let mut counts=vec![count as u32;components];counts.push(1);
            let statement=Statement{counts,public_input:vec![NONCE],initial_ram:vec![],final_ram:vec![],read_once:vec![],log_inv_rate:1};
            let mut samples=vec![];let mut saved_header=None;let mut retained=None;
            for salt in 0..if smoke{2}else{5}{
                // Source operands stay zero/one-live; a fresh mandatory public
                // receipt changes Fiat-Shamir state without changing ABC.
                let mut local_frames=frames.clone();local_frames[components][0][0]=NONCE^salt;
                let mut public=statement.clone();public.public_input[0]=NONCE^salt;
                let total=Instant::now();let packing=Instant::now();
                let(header,words)=pack_frames(key.program(),&local_frames,vec![])?;let pack_ms=ms(packing);let compact_words=words.len();
                let start=Instant::now();let proof=key.prove_owned(&public,&header,words)?;
                let proof_after_pack_ms=ms(start);let complete_ms=ms(total);
                let start=Instant::now();assert!(key.verify(&public,&header,&proof));let verify_ms=ms(start);
                let stack_log=usize::from(header.word_bits).max(leanvm_verifier::MIN_STACKED_LOG);
                let lane_words=1usize<<(stack_log-leanvm_verifier::INITIAL_FOLDING_FACTOR);
                let written=compact_words.max(1).next_multiple_of(lane_words);let lanes=written/lane_words;
                assert_eq!(usize::from(*proof.last().unwrap()),lanes);
                if salt==1{std::fs::write(out.join(format!("full-r{rows}-c{components}-n{count}-live{}.proof",u8::from(live))),&proof)?;saved_header=Some(header.clone());retained=Some(proof.clone());}
                samples.push(json!({"salt":salt,"warmup":salt==0,"packing_ms":pack_ms,"proof_after_pack_ms":proof_after_pack_ms,"complete_prove_ms":complete_ms,
                    "verify_ms":verify_ms,"compact_words":compact_words,"header":header,"proof_bytes":proof.len(),"accepted":true,"unsubscribed":true,
                    "pcs_geometry":{"stack_log":stack_log,"padded_table_words":1usize<<stack_log,"written_lane_words":written,
                        "words_per_lane":lane_words,"written_lanes":lanes,"proof_lane_tag":proof.last().unwrap(),
                        "log_inverse_rate":public.log_inv_rate,"encoded_domain_log":stack_log+public.log_inv_rate as usize}}));
            }
            let mut traced_frames=frames.clone();traced_frames[components][0][0]=NONCE^1;
            let mut traced_public=statement.clone();traced_public.public_input[0]=NONCE^1;
            let(header,words)=pack_frames(key.program(),&traced_frames,vec![])?;
            let trace=trace_profile::Profile::default();let start=Instant::now();
            let proof=tracing::subscriber::with_default(trace.clone(),||key.prove_owned(&traced_public,&header,words))?;
            let diagnostic_ms=ms(start);assert_eq!(proof,retained.unwrap());assert!(key.verify(&traced_public,&header,&proof));
            // Fresh false result and public receipt controls retain every
            // proof stage, rather than stopping at a witness validator.
            let mut false_frames=frames.clone();false_frames[0][0][2]^=1;
            let(header,words)=pack_frames(key.program(),&false_frames,vec![])?;let false_proof=key.prove_owned(&statement,&header,words)?;
            assert!(!key.verify(&statement,&header,&false_proof));
            let mut wrong=statement.clone();wrong.public_input[0]^=1;
            let(header,words)=pack_frames(key.program(),&frames,vec![])?;let valid=key.prove_owned(&statement,&header,words)?;
            assert!(key.verify(&statement,&header,&valid));assert!(!key.verify(&wrong,&header,&valid));
            let mut trailing=valid.clone();trailing.push(0);assert!(!key.verify(&statement,&header,&trailing));
            let abc=inspect(program.components[0].local_r1cs().unwrap(),&frames[0]);
            reports.push(json!({"rows_per_component":rows,"components":components,"count":count,"pattern":if live{"one_live_lane_63_zero"}else{"all_zero"},
                "source_components_including_entry":components+1,"semantic_and_word_operations":components*count*rows/64,
                "boolean_rows":components*rows,"abc_allocated_row_packs":components*rows,"abc_bytes":24*components*rows,
                "abc_kept_row_packs":if live{components*rows}else{0},"per_component_abc":abc,
                "source_build_ms":source_ms,"source_description_bytes":source_bytes,"source_serialization_ms":source_serialize_ms,
                "key_build_ms":key_ms,"key_description_bytes":key_bytes,"key_serialization_ms":key_serialize_ms,"witness_generation_ms":witness_ms,
                "expected_live_primary_words":3*(rows/64)*components*count+1,"saved_header":saved_header,"samples":samples,
                "diagnostic":{"salt":1,"traced_not_in_primary_medians":true,"proof_after_pack_ms":diagnostic_ms,
                    "proof_byte_identical":true,"accepted":true,"spans":trace.report(),"span_paths":trace.tree_report(),"span_fields":trace.field_report()},
                "controls":{"generated_false_result_rejected":true,"wrong_public_receipt_rejected":true,"trailing_byte_rejected":true},
                "scope":"complete existing Boolean Rs64 prover including shared local/native/bus/PCS/transcript stages; do not charge shared setup once per component"}));
        }}
    }
    Ok(json!(reports))
}
fn main()->Outcome<()>{
    let args=std::env::args().skip(1).collect::<Vec<_>>();if args.len()!=2{return Err("usage: zero-pack-pilot FRESH_OUTPUT smoke|pilot".into());}
    let out=PathBuf::from(&args[0]);if out.exists(){return Err("fresh output required".into());}std::fs::create_dir_all(&out)?;
    let smoke=match args[1].as_str(){"smoke"=>true,"pilot"=>false,_=>return Err("unknown mode".into())};
    parallel::set_num_threads(4);parallel::init();assert_eq!(parallel::num_threads(),4);assert_eq!(rayon::current_num_threads(),4);
    let local=local(&out,smoke)?;std::fs::write(out.join("local.json"),serde_json::to_vec_pretty(&local)?)?;
    let complete=full(&out,smoke)?;std::fs::write(out.join("full.json"),serde_json::to_vec_pretty(&complete)?)?;
    std::fs::write(out.join("metadata.json"),serde_json::to_vec_pretty(&json!({"mode":args[1],"native_workers":4,"rayon_workers":4,
        "zero_abc_rows_follow_actual_production_elision":true,"atomic_pack_rows":1,"padded_instances_per_row_pack":64,
        "normalization_rounds_retained":6,"independent_local_endpoint_oracle":true,"full_prover_is_separate_shared_stage_measurement":true,
        "source_constant_warning":"AND bundles have no affine constants; an explicit affine-zero-witness probe demonstrates nonzero ABC",
        "no_backend_rebuild":true,"no_N256_substitution":true,"pilot_warmups_per_cell":1,"pilot_measured_samples_per_cell":4}))?)?;
    println!("{}",json!({"local_cells":local["reports"].as_array().unwrap().len(),"full_cells":complete.as_array().unwrap().len(),"accepted":true}));Ok(())
}
