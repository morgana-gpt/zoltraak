//! Actual maintained preword EVM catalogue: deliberately rejecting once-each cost probe.
//! No source relation, component index, matrix coefficient or port is replaced.
#[path = "../common-layer-profile/support/profile.rs"]
mod trace_profile;
use rcs::{Statement, Verifier, description::{AffineBit, Relation}, programs::evm::circuit,
    verifier::{BooleanBackend, Header, Profile, SparseProgram, pack_frames}};
use serde_json::{Value, json};
use std::{io::Write, path::PathBuf, time::Instant};
type Outcome<T> = Result<T, Box<dyn std::error::Error>>;
type Frames = Vec<Vec<Vec<u64>>>;
const NONCE:u64 = 0xc4d5e6013278ab9f;
const ROOT_IOP_STAGES:[&str;5] = ["Mul256 reduction", "Tiled paired Keccak rounds 11 through 1",
    "Tiled common quadratic layer", "Tiled universal contraction", "Initial tiling"];
fn ms(start:Instant)->f64 { start.elapsed().as_secs_f64()*1000. }
struct CountBytes(usize);
impl Write for CountBytes {
    fn write(&mut self, bytes:&[u8])->std::io::Result<usize> { self.0+=bytes.len(); Ok(bytes.len()) }
    fn flush(&mut self)->std::io::Result<()> { Ok(()) }
}
fn description_bytes(value:&impl serde::Serialize)->Outcome<usize> {
    let mut out=CountBytes(0); serde_json::to_writer(&mut out,value)?; Ok(out.0)
}
fn native_rows(component:&rcs::Component)->&[rcs::description::FieldRow] {
    match &component.relation { Relation::FieldR1cs{rows}|Relation::MixedR1cs{rows,..}=>rows, _=>&[] }
}
fn metadata(source:&rcs::Program,names:&[String],expected:&[Value])->Value {
    assert_eq!(source.components.len(),897); assert_eq!(names.len(),897); assert_eq!(expected.len(),897);
    let mut historical_drift=vec![];
    let components=source.components.iter().enumerate().map(|(id,c)| {
        let layer=c.local_r1cs(); let rows=layer.map_or(0,|l|l.left.len());
        let nonlinear=layer.map_or(0,|l|l.left.iter().zip(&l.right).filter(|(a,b)|!a.terms.is_empty()&&!b.terms.is_empty()).count());
        let support_spans=layer.map_or([0;3],|l|[&l.left,&l.right,&l.add].map(|forms|forms.iter().rposition(|f|f.constant||!f.terms.is_empty()).map_or(0,|i|i+1)));
        let support_rows=*support_spans.iter().max().unwrap();
        let terms=layer.map_or(0,|l|[&l.left,&l.right,&l.add].into_iter().flatten().map(|f|f.terms.len()+usize::from(f.constant)).sum::<usize>());
        let native=native_rows(c); let native_nonlinear=native.iter().filter(|row|!row[0].terms.is_empty()&&!row[1].terms.is_empty()).count();
        let native_terms=native.iter().flatten().map(|f|f.terms.len()+usize::from(f.constant!=[0,0])).sum::<usize>();
        let tuple_words=c.left.iter().chain(&c.right).map(Vec::len).max().unwrap_or(0);
        let kind=match c.relation { Relation::Keccak=>"keccak", Relation::Mul256=>"mul256", _=>"ordinary" };
        let previous=&expected[id]; assert_eq!(previous["id"].as_u64(),Some(id as u64)); assert_eq!(previous["name"].as_str(),Some(names[id].as_str()));
        for(field,actual)in [("witness_words",c.witness_words as usize),("boolean_rows",rows),("boolean_terms",terms),
            ("native_rows",native.len()),("sends",c.left.len()),("receives",c.right.len()),("max_tuple_words",tuple_words)] {
            if previous[field].as_u64()!=Some(actual as u64){
                historical_drift.push(json!({"id":id,"name":names[id],"field":field,"historical_csv":previous[field],"frozen_74_compiler":actual}));
            }
        }
        json!({"id":id,"name":names[id],"kind":kind,"count":1,"review_status":previous["review_status"],"witness_words":c.witness_words,"source_witness_bits":64*u64::from(c.witness_words),
            "boolean_rows":rows,"defined_boolean_rows":rows,"boolean_channel_support_spans":support_spans,
            "boolean_support_span_rows":support_rows,"syntactic_nonlinear_boolean_rows":nonlinear,"other_boolean_rows":rows-nonlinear,
            "boolean_affine_terms":terms,"nominal_processed_boolean_row_packs":support_rows,
            "allocated_boolean_channel_word_packs":support_spans.iter().sum::<usize>(),
            "allocated_boolean_channel_bytes":8*support_spans.iter().sum::<usize>(),"native_rows":native.len(),
            "syntactic_nonlinear_native_rows":native_nonlinear,"other_native_rows":native.len()-native_nonlinear,
            "native_affine_terms":native_terms,"send_slots":c.left.len(),"receive_slots":c.right.len(),"max_tuple_words":tuple_words})
    }).collect::<Vec<_>>();
    assert_eq!(components.iter().filter(|c|c["review_status"].as_str().unwrap().starts_with("unused")).count(),69);
    let sum=|field:&str,ordinary:bool|components.iter().filter(|c|!ordinary||c["kind"]=="ordinary").map(|c|c[field].as_u64().unwrap()).sum::<u64>();
    let historical_sum=|field:&str|expected.iter().map(|v|v[field].as_u64().unwrap()).sum::<u64>();
    json!({"all_definitions_including_69_unused_helpers":true,
        "frozen_compiler_geometry_is_authoritative":true,"historical_csv_geometry_drift":historical_drift,
        "historical_csv_boolean_rows":historical_sum("boolean_rows"),
        "historical_csv_witness_words":historical_sum("witness_words"),
        "historical_csv_boolean_terms":historical_sum("boolean_terms"),
        "unused_helpers":components.iter().filter(|c|c["review_status"].as_str().unwrap().starts_with("unused")).map(|c|json!({"id":c["id"],"name":c["name"]})).collect::<Vec<_>>(),"components":components,"component_count":897,"entry":source.entry,
        "total_source_witness_words":sum("witness_words",false),"total_source_witness_bits":sum("source_witness_bits",false),
        "ordinary_source_witness_words":sum("witness_words",true),"ordinary_source_witness_bits":sum("source_witness_bits",true),
        "actual_boolean_rows":sum("boolean_rows",false),"syntactic_nonlinear_boolean_rows":sum("syntactic_nonlinear_boolean_rows",false),
        "other_boolean_rows":sum("other_boolean_rows",false),"native_rows":sum("native_rows",false),
        "syntactic_nonlinear_native_rows":sum("syntactic_nonlinear_native_rows",false),"other_native_rows":sum("other_native_rows",false),
        "boolean_affine_terms":sum("boolean_affine_terms",false),"native_affine_terms":sum("native_affine_terms",false),
        "boolean_support_span_rows":sum("boolean_support_span_rows",false),
        "nominal_processed_boolean_row_packs":sum("nominal_processed_boolean_row_packs",false),
        "allocated_boolean_channel_word_packs":sum("allocated_boolean_channel_word_packs",false),
        "allocated_boolean_channel_bytes":sum("allocated_boolean_channel_bytes",false)})
}
fn dense_word(component:usize,word:usize)->u64 {
    let mut x=(component as u64).wrapping_mul(0x9e3779b97f4a7c15)^(word as u64)^0xb5297a4d83f26c91;
    x=(x^(x>>30)).wrapping_mul(0xbf58476d1ce4e5b9); x=(x^(x>>27)).wrapping_mul(0x94d049bb133111eb); x^(x>>31)
}
fn witness(source:&rcs::Program,dense:bool)->Frames {
    source.components.iter().enumerate().map(|(id,c)| {
        let frame=match c.relation {
            Relation::Keccak=>{assert_eq!(c.witness_words,50); let frame=witness_runtime::keccak_f_frame([0;25]);
                assert_eq!(frame[0],0xf1258f7940e1dde7); assert!(frame[25..].iter().all(|&x|x==0)); frame.to_vec()},
            Relation::Mul256=>{assert_eq!(c.witness_words,16);vec![0;16]},
            _=>(0..c.witness_words as usize).map(|word|if dense{dense_word(id,word)}else{0}).collect(),
        }; vec![frame]
    }).collect()
}
fn bit(form:&AffineBit,words:&[u64])->bool {
    form.terms.iter().fold(form.constant,|value,&column|value^((words[column as usize/64]>>(column%64))&1!=0))
}
fn abc_inventory(source:&rcs::Program,frames:&Frames)->Value {
    let per_component=source.components.iter().zip(frames).enumerate().map(|(id,(c,frames))|{
        assert_eq!(frames.len(),1); let frame=&frames[0]; let mut kept=0; let mut violated=0;
        if let Some(layer)=c.local_r1cs(){for ((a,b),z)in layer.left.iter().zip(&layer.right).zip(&layer.add){
            let(a,b,z)=(bit(a,frame),bit(b,frame),bit(z,frame));kept+=usize::from(a||b||z);violated+=usize::from((a&&b)!=z);
        }}
        json!({"id":id,"kept_boolean_row_packs":kept,"violated_boolean_rows":violated})
    }).collect::<Vec<_>>();
    let sum=|field:&str|per_component.iter().map(|c|c[field].as_u64().unwrap()).sum::<u64>();
    json!({"kept_boolean_row_packs":sum("kept_boolean_row_packs"),"violated_boolean_rows":sum("violated_boolean_rows"),
        "native_rows_not_scanned_for_satisfaction":true,"per_component":per_component})
}
fn geometry(key:&Verifier,header:&Header,compact:usize,proof:&[u8])->Value {
    let stack=usize::from(header.word_bits).max(leanvm_verifier::MIN_STACKED_LOG);
    let lane=1usize<<(stack-leanvm_verifier::INITIAL_FOLDING_FACTOR);let written=compact.max(1).next_multiple_of(lane);
    assert_eq!(usize::from(*proof.last().unwrap()),written/lane);
    json!({"compact_words":compact,"header_word_bits":header.word_bits,"header_instance_bits":header.instance_bits,
        "component_axis_bits":key.program().components.len().next_power_of_two().trailing_zeros(),
        "row_axis_bits":key.program().output_bits,"source_input_axis_bits":key.program().input_bits,
        "rs64_minimum_instance_axis_bits":6,"tuple_words":key.program().tuple_words,
        "pcs_stack_log":stack,"pcs_table_words":1usize<<stack,"physically_written_lane_words":written,"words_per_lane":lane,
        "written_lanes":written/lane,"proof_lane_tag":proof.last().unwrap(),"encoded_domain_log":stack+1})
}
fn main()->Outcome<()> {
    let args=std::env::args().skip(1).collect::<Vec<_>>();if args.len()!=4{return Err("SOURCE_JSON EXPECTED_INVENTORY_JSON FRESH_OUTPUT geometry|smoke|pilot".into());}
    let output=PathBuf::from(&args[2]);if output.exists(){return Err("fresh output required".into());}std::fs::create_dir_all(&output)?;
    let smoke=match args[3].as_str(){"geometry"|"smoke"=>true,"pilot"=>false,_=>return Err("invalid mode".into())};
    parallel::set_num_threads(4);parallel::init();assert_eq!(parallel::num_threads(),4);assert_eq!(rayon::current_num_threads(),4);
    let started=Instant::now();let(source,names)={let raw=std::fs::read_to_string(&args[0])?;let(program,names)=circuit::compile(&raw,0)?;(program.source,names)};let source_compile_ms=ms(started);
    let expected:Vec<Value>=serde_json::from_slice(&std::fs::read(&args[1])?)?;let inventory=metadata(&source,&names,&expected);
    std::fs::write(output.join("geometry-audit.json"),serde_json::to_vec_pretty(&json!({"source_compile_ms_not_a_proving_sample":source_compile_ms,"inventory":inventory}))?)?;
    if args[3]=="geometry"{println!("{}",json!({"geometry_only":true,"actual_boolean_rows":inventory["actual_boolean_rows"],
        "source_witness_bits":inventory["total_source_witness_bits"],"historical_drift_fields":inventory["historical_csv_geometry_drift"].as_array().unwrap().len()}));return Ok(());}

    let context=source.components.iter().position(|c|!matches!(c.relation,Relation::Keccak|Relation::Mul256)
        &&c.local_r1cs().is_none_or(|l|l.left.is_empty())&&native_rows(c).is_empty()&&c.witness_words>0).unwrap();
    let started=Instant::now();let source_description_bytes=description_bytes(&source)?;let source_serialize_ms=ms(started);
    let started=Instant::now();let sparse=SparseProgram::from_rcs(&source,Profile{boolean:BooleanBackend::Rs64,..Default::default()})?;let sparse_lower_ms=ms(started);
    let mut channels=std::collections::BTreeMap::<String,usize>::new();for entry in &sparse.tensor{*channels.entry(format!("{:?}",entry.channel)).or_default()+=1;}
    let sparse_entries=sparse.tensor.len();let subcircuits=sparse.subcircuits.len();
    // The dedicated Keccak port is implicit in this sparse API and is inserted
    // by the frozen compiler/support cache; it is not in sparse.tensor.
    let keccak_id=source.components.iter().position(|c|matches!(c.relation,Relation::Keccak)).unwrap();
    let fixed_keccak_entries=3200+usize::from(keccak_id!=0);
    let started=Instant::now();let key=Verifier::from_sparse(sparse)?;let key_build_ms=ms(started);
    let started=Instant::now();let key_description_bytes=description_bytes(key.program())?;let key_serialize_ms=ms(started);
    let statement=Statement{counts:vec![1;source.components.len()],public_input:vec![],initial_ram:vec![],final_ram:vec![],read_once:vec![],log_inv_rate:1};
    assert_eq!(source.components.iter().filter(|c|matches!(c.relation,Relation::Keccak)).count(),1);
    assert_eq!(source.components.iter().filter(|c|matches!(c.relation,Relation::Mul256)).count(),1);
    std::fs::write(output.join("setup.json"),serde_json::to_vec_pretty(&json!({"inventory":inventory,"source_compile_ms":source_compile_ms,
        "source_rcs_description_bytes":source_description_bytes,"source_serialize_ms":source_serialize_ms,"sparse_lower_ms":sparse_lower_ms,
        "key_build_ms":key_build_ms,"key_description_bytes":key_description_bytes,"key_serialize_ms":key_serialize_ms,
        "sparse_nonzero_entries_before_canonical_combination":sparse_entries,
        "dedicated_keccak_fixed_entries_added_inside_compiler":fixed_keccak_entries,
        "combined_matrix_entries_before_canonical_combination":sparse_entries+fixed_keccak_entries,"sparse_entries_by_channel":channels,"authored_subcircuits":subcircuits,
        "fresh_context_actual_component":context,"fresh_context_name":names[context],"fresh_context_word":0,"fresh_context_no_local_boolean_or_native_rows":true,
        "no_bridge_no_remap_no_replacement_relations":true,"source_is_actual_catalogue_but_frames_are_deliberately_not_an_execution":true}))?)?;
    eprintln!("{}",json!({"source_compiled":true,"components":source.components.len(),"key_build_ms":key_build_ms,"source_compile_ms":source_compile_ms}));
    let mut reports=vec![];
    for dense in if smoke{vec![false]}else{vec![false,true]} {
        let pattern=if dense{"deterministic_dense_ordinary"}else{"zero_ordinary"};let started=Instant::now();let mut frames=witness(&source,dense);let witness_ms=ms(started);
        frames[context][0][0]=NONCE;let started=Instant::now();let abc=abc_inventory(&source,&frames);let abc_scan_ms=ms(started);assert!(abc["violated_boolean_rows"].as_u64().unwrap()>0);
        let mut samples=vec![];let mut retained=None;
        for salt in if smoke{vec![1]}else{(0..5).collect::<Vec<_>>()} {
            frames[context][0][0]=NONCE^salt;let total_start=Instant::now();let started=Instant::now();let(header,words)=pack_frames(key.program(),&frames,vec![])?;let packing_ms=ms(started);let compact=words.len();
            let started=Instant::now();let proof=key.prove_owned(&statement,&header,words)?;let prove_after_pack_ms=ms(started);let complete_producer_ms=ms(total_start);
            let started=Instant::now();let accepted=key.verify(&statement,&header,&proof);let reject_ms=ms(started);assert!(!accepted);
            let actual_geometry=geometry(&key,&header,compact,&proof);
            if salt==1{std::fs::write(output.join(format!("{pattern}.proof")),&proof)?;std::fs::write(output.join(format!("{pattern}.frames.json")),serde_json::to_vec(&frames)?)?;
                std::fs::write(output.join(format!("{pattern}.header.json")),serde_json::to_vec(&header)?)?;retained=Some(proof.clone());}
            samples.push(json!({"salt":salt,"warmup":salt==0,"smoke_only":smoke,"unsubscribed":true,"packing_ms":packing_ms,
                "prove_after_pack_ms":prove_after_pack_ms,"complete_producer_ms":complete_producer_ms,"rejection_ms_not_valid_verification_cost":reject_ms,
                "accepted":accepted,"expected_rejection":true,"proof_bytes":proof.len(),"geometry":actual_geometry}));
            eprintln!("{}",json!({"pattern":pattern,"salt":salt,"complete_producer_ms":complete_producer_ms,"accepted":accepted,"expected_rejection":true}));
        }
        frames[context][0][0]=NONCE^1;let(header,words)=pack_frames(key.program(),&frames,vec![])?;let trace=trace_profile::Profile::default();let started=Instant::now();
        let proof=tracing::subscriber::with_default(trace.clone(),||key.prove_owned(&statement,&header,words))?;let traced_ms=ms(started);assert_eq!(proof,retained.unwrap());assert!(!key.verify(&statement,&header,&proof));
        let spans=trace.report();let paths=trace.tree_report();
        let roots=paths.as_array().unwrap().iter().filter(|v|v["path"].as_array().unwrap().len()==1).cloned().collect::<Vec<_>>();
        let root_ms=|name:&str|{
            let matches=roots.iter().filter(|v|v["path"][0].as_str()==Some(name)).collect::<Vec<_>>();
            assert_eq!(matches.len(),1,"one exact singleton root {name}");
            assert_eq!(matches[0]["calls"].as_u64(),Some(1));matches[0]["inclusive_ms"].as_f64().unwrap()
        };
        let iop_sum=ROOT_IOP_STAGES.iter().map(|name|root_ms(name)).sum::<f64>();
        let _scatter_ms=root_ms("Tiled scatter and linear maps");
        let commitment_ms=root_ms("Tiled commitment");let pcs_ms=root_ms("Tiled PCS opening");
        // Include OOD and any other genuine root; never sum nested spans here.
        let all_root_sum_ms=roots.iter().map(|v|v["inclusive_ms"].as_f64().unwrap()).sum::<f64>();
        let unspanned_residual_ms=traced_ms-all_root_sum_ms;assert!(unspanned_residual_ms>=0.);
        reports.push(json!({"pattern":pattern,"witness_generation_ms":witness_ms,"abc_inventory_ms_outside_proving":abc_scan_ms,"actual_abc":abc,"samples":samples,
            "diagnostic":{"salt":1,"traced_not_in_primary_medians":true,"proof_after_pack_ms":traced_ms,"proof_byte_identical":true,"expected_rejection":true,
                "nonoverlapping_root_iop_stages":ROOT_IOP_STAGES,"nonoverlapping_root_iop_sum_ms":iop_sum,"all_nonoverlapping_root_sum_ms":all_root_sum_ms,
                "unspanned_producer_residual_ms":unspanned_residual_ms,
                "inclusive_producer_minus_commitment_and_pcs_ms":traced_ms-commitment_ms-pcs_ms,
                "all_nonoverlapping_roots":roots,"spans":spans,"span_paths":paths,"span_fields":trace.field_report()}}));
        std::fs::write(output.join("reports.json"),serde_json::to_vec_pretty(&reports)?)?;
    }
    std::fs::write(output.join("statement.json"),serde_json::to_vec(&statement)?)?;
    println!("{}",json!({"completed":true,"mode":args[3],"components":source.components.len(),"expected_false_trace":true}));Ok(())
}
