//! One heterogeneous cold-once synthetic Boolean/Rs64 geometry calibration.
#[path = "../common-layer-profile/support/profile.rs"]
mod trace_profile;
use rcs::{Statement,Verifier,dsl::{Builder,Program as DslProgram},verifier::{BooleanBackend,Channel,Component,Profile,Header,SparseProgram,View,pack_frames}};
use serde_json::{Value,json};
use std::{path::PathBuf,time::Instant};
type Outcome<T>=Result<T,Box<dyn std::error::Error>>;
type Frames=Vec<Vec<Vec<u64>>>;
const NONCE:u64=0xc4d5e6013278ab9f;
fn ms(start:Instant)->f64{start.elapsed().as_secs_f64()*1000.}
fn definition(rows:usize)->rcs::dsl::Definition{
    let mut body=Builder::new(3*rows.div_ceil(64));
    for row in 0..rows{let word=row/64;let bit=(row%64)as u8;
        body.assert_bit_product(body.input(3*word).bit(bit),body.input(3*word+1).bit(bit),body.input(3*word+2).bit(bit));}
    body.finish_permutation(&[])
}
// The RCS front end rejects zero-width definitions. Lower valid nonempty bodies
// first, then use the public sparse compiler input to retain all catalogue gaps.
// Empty placeholders have no source columns, tensor entries, subcircuits or visits.
const CATALOGUE_SLOTS:usize=415;
const ENTRY:usize=415;
fn source(rows:&[usize])->Outcome<SparseProgram>{
    assert_eq!(rows.len(),CATALOGUE_SLOTS);
    let active=rows.iter().enumerate().filter_map(|(i,&r)|(r>0).then_some(i)).collect::<Vec<_>>();
    assert_eq!(active.len(),352);
    let mut definitions=active.iter().map(|&i|definition(rows[i])).collect::<Vec<_>>();
    definitions.push(Builder::new(1).finish(&[]).word_frame());
    let compact=DslProgram::compile(active.len()as u32,definitions)?.source;
    for(&index,component)in active.iter().zip(&compact.components){
        let layer=component.local_r1cs().unwrap();assert_eq!(layer.left.len(),rows[index]);
        assert!([&layer.left,&layer.right,&layer.add].into_iter().all(|forms|forms.iter().all(|form|!form.constant&&form.terms.len()==1)));
    }
    let mut sparse=SparseProgram::from_rcs(&compact,Profile{boolean:BooleanBackend::Rs64,..Default::default()})?;
    assert!(sparse.subcircuits.is_empty());
    let lowered=std::mem::take(&mut sparse.components);
    let placeholder=Component{view:View::Bit,boolean_words:Some(0),keccak:false,mul256:false,slots:[0,0]};
    sparse.components=vec![placeholder;CATALOGUE_SLOTS+1];
    for(compact_index,&index)in active.iter().enumerate(){sparse.components[index]=lowered[compact_index];}
    sparse.components[ENTRY]=lowered[active.len()];
    let mut receipt_id_rewrites=0;
    for entry in &mut sparse.tensor{
        let old=entry.component as usize;
        // The generated public receipt embeds its component ID as a WORD,
        // independently of Entry.component's tensor coordinate.
        if old==active.len() && matches!(entry.channel,Channel::Right) && entry.row==1 && entry.column.is_none(){
            assert_eq!(entry.coefficient,[active.len()as u64,0]);
            entry.coefficient=[ENTRY as u64,0];receipt_id_rewrites+=1;
        }
        entry.component=if old==active.len(){ENTRY}else{active[old]}as u32;
    }
    assert_eq!(receipt_id_rewrites,1);
    sparse.entry=ENTRY as u32;
    let mut counts=vec![[0usize;3];CATALOGUE_SLOTS+1];
    for entry in &sparse.tensor{
        let index=entry.component as usize;
        if index==ENTRY{continue;}
        let channel=match entry.channel{Channel::BitA=>0,Channel::BitB=>1,Channel::BitC=>2,_=>panic!("unexpected synthetic channel")};
        assert!(rows[index]>0 && (entry.row as usize)<rows[index]);
        assert!(entry.column.is_some() && entry.coefficient==[1,0]);
        counts[index][channel]+=1;
    }
    for(index,&rows)in rows.iter().enumerate(){
        assert_eq!(counts[index],[rows;3]);
        if rows==0{assert_eq!(sparse.components[index],placeholder);}
    }
    assert_eq!(sparse.entry,415);
    Ok(sparse)
}
fn serialize_sparse(source:&SparseProgram)->Outcome<Vec<u8>>{
    use serde::ser::SerializeMap;
    let mut serializer=serde_json::Serializer::new(Vec::new());
    let mut map=serde::Serializer::serialize_map(&mut serializer,Some(8))?;
    map.serialize_entry("profile",&source.profile)?;map.serialize_entry("entry",&source.entry)?;
    map.serialize_entry("input_bits",&source.input_bits)?;map.serialize_entry("output_bits",&source.output_bits)?;
    map.serialize_entry("tuple_words",&source.tuple_words)?;map.serialize_entry("components",&source.components)?;
    map.serialize_entry("tensor",&source.tensor)?;map.serialize_entry("subcircuits",&source.subcircuits)?;
    map.end()?;Ok(serializer.into_inner())
}
fn witness(rows:&[usize],live:bool,nonce:u64)->Frames{
    let mut frames=rows.iter().map(|&rows|{
        if rows==0{return vec![];}
        let mut frame=vec![0;3*rows.div_ceil(64)];
        if live{for group in 0..rows.div_ceil(64){let bits=(rows-64*group).min(64);let mask=if bits==64{u64::MAX}else{(1u64<<bits)-1};
            frame[3*group..3*group+3].fill(mask);}}
        vec![frame]
    }).collect::<Frames>();frames.push(vec![vec![nonce]]);
    assert_eq!(frames.len(),416);
    for(i,&row)in rows.iter().enumerate(){assert_eq!(frames[i].len(),usize::from(row>0));}
    frames
}
fn statement(rows:&[usize],nonce:u64)->Statement{
    let mut counts=rows.iter().map(|&r|u32::from(r>0)).collect::<Vec<_>>();counts.push(1);
    Statement{counts,public_input:vec![nonce],initial_ram:vec![],final_ram:vec![],read_once:vec![],log_inv_rate:1}
}
fn geometry(header:&Header,compact:usize,proof:&[u8],key:&Verifier)->Value{
    let stack=usize::from(header.word_bits).max(leanvm_verifier::MIN_STACKED_LOG);
    let lane=1usize<<(stack-leanvm_verifier::INITIAL_FOLDING_FACTOR);
    let written=compact.max(1).next_multiple_of(lane);
    assert_eq!(usize::from(*proof.last().unwrap()),written/lane);
    json!({"compact_words":compact,"compact_word_bits":header.word_bits,"instance_axis_bits":header.instance_bits,
        "component_axis_bits":key.program().components.len().next_power_of_two().trailing_zeros(),
        "boolean_row_axis_bits":key.program().output_bits,"input_axis_bits":key.program().input_bits,
        "pcs_stack_log":stack,"pcs_table_words":1usize<<stack,"physically_written_lane_words":written,
        "words_per_lane":lane,"written_lanes":written/lane,"proof_lane_tag":proof.last().unwrap(),"encoded_domain_log":stack+1})
}
fn main()->Outcome<()>{
    let args=std::env::args().skip(1).collect::<Vec<_>>();if args.len()!=2{return Err("usage: heterogeneous-pad FRESH_OUTPUT SHAPE_JSON".into());}
    let output=PathBuf::from(&args[0]);if output.exists(){return Err("fresh output required".into());}std::fs::create_dir_all(&output)?;
    parallel::set_num_threads(4);parallel::init();assert_eq!(parallel::num_threads(),4);assert_eq!(rayon::current_num_threads(),4);
    let shape:Value=serde_json::from_slice(&std::fs::read(&args[1])?)?;
    assert_eq!(shape["entry_slot"].as_u64(),Some(415));
    let slots=shape["catalogue_slots"].as_array().unwrap();assert_eq!(slots.len(),415);
    let rows=slots.iter().enumerate().map(|(i,slot)|{assert_eq!(slot["index"].as_u64(),Some(i as u64));
        let rows=slot["synthetic_rows"].as_u64().unwrap()as usize;
        assert_eq!(slot["visits"].as_u64(),Some(u64::from(rows>0)));rows}).collect::<Vec<_>>();
    assert_eq!(rows.iter().filter(|&&r|r>0).count(),352);
    for body in shape["retained_bodies"].as_array().unwrap(){
        let index=body["inventory_index"].as_u64().unwrap()as usize;
        assert_eq!(rows[index],body["boolean_rows"].as_u64().unwrap()as usize);
    }
    let total:usize=rows.iter().sum();assert_eq!(total,655888);
    let started=Instant::now();let program=source(&rows)?;let source_build_ms=ms(started);
    let sparse_tensor_entries=program.tensor.len();
    let started=Instant::now();let description=serialize_sparse(&program)?;let source_description_bytes=description.len();let source_serialize_ms=ms(started);drop(description);
    let started=Instant::now();let key=Verifier::from_sparse(program)?;let key_build_ms=ms(started);
    assert_eq!(key.program().entry,415);assert_eq!(key.program().components.len(),416);
    let started=Instant::now();let description=serde_json::to_vec(key.program())?;let key_description_bytes=description.len();let key_serialize_ms=ms(started);drop(description);
    let expected_words=3*rows.iter().map(|rows|rows.div_ceil(64)).sum::<usize>()+1;assert_eq!(expected_words,31387);
    std::fs::write(output.join("setup.json"),serde_json::to_vec_pretty(&json!({"source_build_ms":source_build_ms,
        "source_description_bytes":source_description_bytes,"source_serialize_ms":source_serialize_ms,"key_build_ms":key_build_ms,
        "key_description_bytes":key_description_bytes,"key_serialize_ms":key_serialize_ms,"input_catalogue_slots":415,
        "catalogue_slots_with_entry":416,"active_synthetic_bodies":352,"empty_count_zero_placeholders":63,"sparse_tensor_entries":sparse_tensor_entries,"actual_ragged_rows":total,"synthetic_affine_terms":3*total,
        "source_frame_words":expected_words,"source_frame_bytes":8*expected_words,"abc_nominal_row_packs":total,"abc_bytes":24*total,
        "row_shape_source":shape,"no_real_evm_native_rows_or_resource_ports":true,"minimal_public_entry_receipt_retained":true}))?)?;
    let mut reports=vec![];let mut retained_live=None;
    for live in [false,true]{let label=if live{"all_retained_one_live_lane"}else{"all_zero_abc"};
        let started=Instant::now();let frames=witness(&rows,live,NONCE);let witness_ms=ms(started);
        let mut samples=vec![];let mut retained=None;
        for salt in 0..5u64{
            let mut fresh=frames.clone();fresh[ENTRY][0][0]=NONCE^salt;let public=statement(&rows,NONCE^salt);
            let total_start=Instant::now();let started=Instant::now();let(header,words)=pack_frames(key.program(),&fresh,vec![])?;
            let packing_ms=ms(started);assert_eq!(words.len(),expected_words);let compact=words.len();
            let started=Instant::now();let proof=key.prove_owned(&public,&header,words)?;let proof_after_pack_ms=ms(started);let complete_prove_ms=ms(total_start);
            let started=Instant::now();assert!(key.verify(&public,&header,&proof));let verify_ms=ms(started);
            let actual_geometry=geometry(&header,compact,&proof,&key);
            if salt==1{std::fs::write(output.join(format!("{label}.proof")),&proof)?;
                std::fs::write(output.join(format!("{label}.frames.json")),serde_json::to_vec(&fresh)?)?;
                std::fs::write(output.join(format!("{label}.statement.json")),serde_json::to_vec(&public)?)?;
                std::fs::write(output.join(format!("{label}.header.json")),serde_json::to_vec(&header)?)?;
                retained=Some(proof.clone());
                if live{retained_live=Some((header.clone(),proof.clone()));}}
            samples.push(json!({"salt":salt,"warmup":salt==0,"unsubscribed":true,"packing_ms":packing_ms,"proof_after_pack_ms":proof_after_pack_ms,
                "complete_prove_ms":complete_prove_ms,"verify_ms":verify_ms,"proof_bytes":proof.len(),"accepted":true,"geometry":actual_geometry}));
            eprintln!("{}",json!({"pattern":label,"salt":salt,"complete_prove_ms":complete_prove_ms,"accepted":true}));
        }
        let mut fresh=frames.clone();fresh[ENTRY][0][0]=NONCE^1;let public=statement(&rows,NONCE^1);
        let(header,words)=pack_frames(key.program(),&fresh,vec![])?;let trace=trace_profile::Profile::default();let started=Instant::now();
        let proof=tracing::subscriber::with_default(trace.clone(),||key.prove_owned(&public,&header,words))?;let traced_ms=ms(started);
        assert_eq!(proof,retained.unwrap());assert!(key.verify(&public,&header,&proof));
        reports.push(json!({"pattern":label,"witness_generation_ms":witness_ms,"nominal_row_packs":total,"kept_row_packs":if live{total}else{0},
            "samples":samples,"diagnostic":{"salt":1,"traced_not_in_primary_medians":true,"proof_after_pack_ms":traced_ms,"proof_byte_identical":true,
                "accepted":true,"spans":trace.report(),"span_paths":trace.tree_report(),"span_fields":trace.field_report()}}));
        std::fs::write(output.join("reports.json"),serde_json::to_vec_pretty(&reports)?)?;
    }
    let mut bad=witness(&rows,true,NONCE^1);bad[0][0][2]^=1;let public=statement(&rows,NONCE^1);
    let(header,words)=pack_frames(key.program(),&bad,vec![])?;let false_proof=key.prove_owned(&public,&header,words)?;
    assert!(!key.verify(&public,&header,&false_proof));std::fs::write(output.join("false-result.proof"),&false_proof)?;
    let(header,proof)=retained_live.unwrap();let mut wrong=public.clone();wrong.public_input[0]^=1;assert!(!key.verify(&wrong,&header,&proof));
    std::fs::write(output.join("controls.json"),serde_json::to_vec_pretty(&json!({"fresh_complete_false_result_proof_rejected":true,
        "fixed_valid_proof_wrong_public_receipt_rejected":true,"native_workers":4,"rayon_workers":4,"source_semantics":"synthetic AND only; heterogeneous shape calibration, not EVM or payload time"}))?)?;
    println!("{}",json!({"patterns":2,"unsubscribed_samples":10,"byte_identical_diagnostics":2,"false_controls":2,"accepted":true}));Ok(())
}
