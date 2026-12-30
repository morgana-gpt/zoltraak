pub use rcs::{Error, ErrorPath, ErrorType, Result, K};
pub use rcs::word_chiplets;
#[path = "/home/codex/work/lean-agents/word-arithmetic-migration/.local/word_current.rs"]
mod word;
use std::collections::BTreeMap;
use word::*;
use word::link::{Boundary, PublicCall};
fn next(seed: &mut u64) -> u64 { *seed ^= *seed << 13; *seed ^= *seed >> 7; *seed ^= *seed << 17; *seed }
fn random(seed: &mut u64) -> [u64; 4] { std::array::from_fn(|_| next(seed)) }
fn price(w: u64) -> u64 { 3 * w + w * w / 512 }
fn quote(a: &[u64]) -> Vec<u64> {
    let (gas, old) = (a[0], a[1]);
    if a[6..10].iter().all(|&v| v == 0) { return vec![gas, old, 0]; }
    let limit = (1u64 << 26) - 1;
    let required = ((a[2] & limit) + (a[6] & limit) + 31) / 32;
    let extent = if required > old { required & ((1 << 21) - 1) } else { old };
    let invalid = a[2] > limit || a[3..6].iter().any(|&v| v != 0)
        || a[6] > limit || a[7..10].iter().any(|&v| v != 0) || required >= 1 << 21;
    if invalid { return vec![0, extent, 1]; }
    let cost = if required > old { price(required) - price(old) } else { 0 };
    if gas < cost { vec![0, extent, 1] } else { vec![gas - cost, extent, 0] }
}
fn bytes(a: &[u64]) -> Vec<u8> { a.iter().rev().flat_map(|v| v.to_be_bytes()).collect() }
fn limbs(a: &[u8]) -> Vec<u64> { a.chunks_exact(8).rev().map(|c| u64::from_be_bytes(c.try_into().unwrap())).collect() }
fn full_proof(name: &str, sources: &[Compiled], frames: &[Vec<Vec<u64>>], boundary: &Boundary)
    -> std::result::Result<(usize, usize), Box<dyn std::error::Error>> {
    let counts = frames.iter().map(|v| v.len() as u32).collect::<Vec<_>>();
    assert!(counts.iter().all(|&v| v > 0));
    let program = word::link::program(sources, &counts, boundary)?;
    let proof = program.prove(frames)?; assert!(program.verify(&proof));
    std::fs::write(format!(".local/{name}.proof"), &proof)?;
    let mut bad_result = boundary.clone(); bad_result.calls[0].results[0] ^= 1;
    assert!(!word::link::program(sources, &counts, &bad_result)?.verify(&proof));
    let mut bad_argument = boundary.clone(); bad_argument.calls[0].arguments[0] ^= 1;
    assert!(!word::link::program(sources, &counts, &bad_argument)?.verify(&proof));
    println!("{name}: accepted {} public calls, rejected altered argument and result; {} proof bytes", boundary.calls.len(), proof.len());
    Ok((proof.len(), 2))
}
fn main() -> std::result::Result<(), Box<dyn std::error::Error>> {
    parallel::set_num_threads(4); parallel::init();
    let sources = compile_library(&std::fs::read_to_string(".local/memory-copy-sources.json")?, &BTreeMap::new())?;
    assert_eq!(sources.len(), 42);
    let memory = &sources[..10]; let copies = &sources[10..];
    let mut frames = vec![vec![]; 10]; let mut boundary = Boundary::default();
    let mut seed = 0x636f70795f6d656d;
    let mut cases = Vec::new();
    for old in [0, 1, 255, 256, 511, 512, (1 << 21) - 1] {
        for (off, count) in [(0,0), (0,1), (31,1), (32,1), (old*32,1), ((1<<26)-1,1), ((1<<26)-1,(1<<26)-1)] {
            let required = (off + count + 31) / 32;
            let cost = if required > old { price(required) - price(old) } else { 0 };
            for gas in [0, cost.saturating_sub(1).min(u32::MAX as u64), cost.min(u32::MAX as u64), u32::MAX as u64] {
                cases.push(vec![gas,old,off,0,0,0,count,0,0,0]);
            }
        }
    }
    for _ in 0..128 {
        let old = next(&mut seed) & ((1 << 21) - 1); let gas = next(&mut seed) & u32::MAX as u64;
        let offset = random(&mut seed); let mut count = random(&mut seed);
        if next(&mut seed) & 3 == 0 { count = [0; 4]; }
        cases.push([vec![gas,old],offset.to_vec(),count.to_vec()].concat());
    }
    let mut native = 0; let mut wrong_conformations = 0;
    for arguments in &cases {
        let expected = quote(arguments);
        for (name, group, wanted) in [("memory_expand",vec![1,2,3],u32::from(expected[2]==0)), ("memory_quote",vec![5,6,7,8,9],1)] {
            let mut admitted = 0;
            for i in group {
                let execution = memory[i].evaluate(arguments)?;
                if execution.admitted {
                    let result = if name=="memory_expand" { &expected[..2] } else { &expected[..] };
                    assert_eq!(execution.returns,result,"{} arguments {arguments:?}",memory[i].source().name);
                    native += 1; admitted += 1;
                    if frames[i].len() < 8 {
                        frames[i].push(execution.frame);
                        boundary.calls.push(PublicCall{callee:name.into(),arguments:arguments.clone(),results:result.to_vec()});
                    }
                } else { wrong_conformations += 1; }
            }
            assert_eq!(admitted,wanted,"{name} {arguments:?}");
        }
    }
    for old in [0,1,255,256,511,512,(1<<21)-2] {
        let cost = price(old+1)-price(old);
        for gas in [cost.saturating_sub(1),cost,u32::MAX as u64] {
            let args=vec![gas,old,old+1]; let e=memory[4].evaluate(&args)?;
            assert_eq!(e.admitted,gas>=cost);
            if e.admitted { assert_eq!(e.returns,[gas-cost,old+1]); native+=1;
                frames[4].push(e.frame);boundary.calls.push(PublicCall{callee:"memory_grow_one".into(),arguments:args,results:e.returns}); }
        }
    }
    for gas in [0,1,u32::MAX as u64] { let args=vec![gas];let e=memory[0].evaluate(&args)?; assert!(e.admitted);
        frames[0].push(e.frame);boundary.calls.push(PublicCall{callee:"frame_gas_admit".into(),arguments:args,results:vec![gas]});native+=1; }
    assert!(!memory[0].evaluate(&[1<<32])?.admitted);
    let (memory_bytes, mut negatives)=full_proof("memory-helpers",memory,&frames,&boundary)?;
    let mut copy_frames=vec![vec![];32]; let mut copy_boundary=Boundary::default(); let mut copy_cases=0;
    for zero in [false,true] { for source in 0..32 { for target in 0..32 {
        let old=random(&mut seed);let first=random(&mut seed);let second=random(&mut seed);
        let max_count=32-target;
        let count=if source%8==0{max_count}else{next(&mut seed)as usize%(max_count+1)};
        let valid=if zero{next(&mut seed)as usize%(count+1)}else{count};
        let mut expected=bytes(&old);let source_bytes=[bytes(&first),bytes(&second)].concat();
        for j in 0..count { expected[target+j]=if j<valid{source_bytes[source+j]}else{0}; }
        let mut args=[old.to_vec(),first.to_vec(),second.to_vec(),vec![source as u64,target as u64,count as u64]].concat();
        if zero{args.push(valid as u64);}
        let index=usize::from(zero)*16+(source/8)*4+target/8;
        let e=copies[index].evaluate(&args)?;assert!(e.admitted,"{} {args:?}",copies[index].source().name);assert_eq!(e.returns,limbs(&expected));
        copy_cases+=1;
        if copy_frames[index].len()<3 {copy_frames[index].push(e.frame);copy_boundary.calls.push(PublicCall{callee:if zero{"copy_fragment"}else{"copy_tail"}.into(),arguments:args.clone(),results:limbs(&expected)});}
        if source%8==0&&target%8==0 { let wrong=(index/16)*16+((source/8+1)%4)*4+target/8;assert!(!copies[wrong].evaluate(&args)?.admitted);wrong_conformations+=1; }
    }}}
    let (copy_bytes,n)=full_proof("copy-helpers",copies,&copy_frames,&copy_boundary)?;negatives+=n;
    let prefix=compile_library(&std::fs::read_to_string(".local/prefix-source.json")?,&BTreeMap::new())?;
    let mut prefix_frames=vec![vec![]];let mut prefix_boundary=Boundary::default();
    for count in (0..=64).chain([u64::MAX]) {let e=prefix[0].evaluate(&[count])?;assert!(e.admitted);
        let mut expected=vec![0;32];expected[..(count.min(32)as usize)].fill(255);assert_eq!(e.returns,limbs(&expected));
        prefix_frames[0].push(e.frame);prefix_boundary.calls.push(PublicCall{callee:"prefix_fixture".into(),arguments:vec![count],results:limbs(&expected)});}
    let (prefix_bytes,n)=full_proof("byte-prefix",&prefix,&prefix_frames,&prefix_boundary)?;negatives+=n;
    let summary=serde_json::json!({"memorySources":10,"copySources":32,"memoryInputs":cases.len(),"admittedMemoryCases":native,"copyOffsetCases":copy_cases,"prefixCases":66,"rejectedOtherConformations":wrong_conformations,"completeLinkedWhirProofsAccepted":3,"alteredPublicArgumentOrResultProofsRejected":negatives,"proofBytes":{"memory":memory_bytes,"copy":copy_bytes,"prefix":prefix_bytes},"scope":"direct helper integer/byte semantics plus authenticated callable arguments and results; no full EVM/world-state equivalence claim"});
    std::fs::write(".local/memory-copy-validation.json",serde_json::to_vec_pretty(&summary)?)?;println!("{summary}");Ok(())
}
