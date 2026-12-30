from pathlib import Path
import json, hashlib, statistics as st, shutil, subprocess
root=Path('/home/codex/work/lean')
a=Path('/home/codex/work/evm-message-proof-artifacts/final-lazy-prover')
old=Path('/home/codex/work/evm-message-proof-artifacts/final-large-scaling/proofs')
report=json.loads((a/'large/report.json').read_text());runs=report['runs']
assert len(runs)==13 and all(x['accepted'] and x['changed_statement_rejected'] for x in runs)
comparisons=[]
for run in runs:
    name=f"{run['round']}-{run['copies']}x-proof.bin"
    new=a/'large'/name; previous=old/name
    assert new.read_bytes()==previous.read_bytes(),name
    comparisons.append({'path':name,'bytes':new.stat().st_size,'sha256':hashlib.sha256(new.read_bytes()).hexdigest(),'same_previous_integrated_proof':True})
for n in [512,1024,1536,2048]:
    for kind in ['header','statement']:
        name=f'{n}x-{kind}.json'
        assert json.loads((a/'large'/name).read_text())==json.loads((old/name).read_text()),name
    ps=[x['sha256']for x in comparisons if x['path'].endswith(f'-{n}x-proof.bin')]
    assert len(set(ps))==1 and len(ps)==3
cli=json.loads((a/'cli-checks.json').read_text())
cli_report=json.loads((a/'cli/report.json').read_text())
manifest=json.loads((root/'.local/integrated-lazy-prover/manifest.json').read_text())
for f in manifest['files']:assert hashlib.sha256(Path(f['path']).read_bytes()).hexdigest()==f['sha256'],f['path']
algorithms=['src/verifier/prover/cubic/ranges.rs','src/verifier/prover/cubic/scheduling_tests.rs','src/verifier/prover/cubic.rs','src/recursive_tensor.rs','src/verifier/matrices.rs','src/verifier/matrices/tests.rs','src/verifier/mod.rs']
for f in algorithms:
    assert (root/f).read_bytes()==subprocess.check_output(['git','show','1bb30176777c0132a928adb5bb238407be60c51b:'+f]),f
for f in ['src/verifier/prover/tables.rs','src/verifier/prover/layer.rs']:
    assert (root/f).read_bytes()==subprocess.check_output(['git','show','f5a0db850380963e807107a6d73152caa1002ab4:'+f]),f
rows=[]
for n in [512,1024,1536,2048]:
    group=[x for x in runs if x['copies']==n]; times=[x['prove_ms']for x in group]
    rows.append({'copies':n,'summed_execution_gas':14749*n,'median_ms':st.median(times),'min_ms':min(times),'max_ms':max(times),'pcs_log':group[0]['pcs']['pcs_stack_log'],'matrix_median_ms':st.median(x['phase_profile']['Contraction inactive matrices'][1] for x in group),'matrix_min_ms':min(x['phase_profile']['Contraction inactive matrices'][1]for x in group),'matrix_max_ms':max(x['phase_profile']['Contraction inactive matrices'][1]for x in group),'samples_ms':times})
for r in rows:r['ratio_to_512']=r['median_ms']/rows[0]['median_ms']
summary={'runtime_commit':manifest['source_commit'],'adopted_core':manifest['adopted_core'],'scope':'Final adopted main source; fixed EVM program/key/profile/parameters, closed reset-workload repetition. Final CLI first use and separately measured substantial-work post-initialization scaling; not transaction/block throughput.','cli':cli,'cli_other_costs':{k:cli_report[k]for k in ['compile_ms','prepare_ms','key_prepare_ms','max_rss_kib']},'large':{'accepted_proofs':13,'changed_statement_rejections':13,'exact_previous_proof_pairs':13,'header_statement_pairs':8,'rows':rows,'peak_process_rss_kib':max(x['max_rss_kib']for x in runs),'RLIMIT_AS_bytes':24*1024**3,'cold_warmup_ms':runs[0]['prove_ms'],'cold_warmup_maps_ms':runs[0]['phase_profile']['Tiled scatter and linear maps'][1],'matrix_ms_all_sample_range':[min(r['matrix_min_ms']for r in rows),max(r['matrix_max_ms']for r in rows)],'comparisons':comparisons},'source_checks':{'two_core_files_exact_f5':True,'seven_algorithm_files_exact_1bb':True,'all_build_file_hashes_match':True,'native_tool_build':True,'native_all_targets_bitz':True},'prior_paired_lazy_report':'6c8fb6ec2c1207737275e40fee97bffbedb67d20','caveat':'Earlier lazy candidate paired warm effects mixed: original512+4.71%, allfive matchedgas medians decrease; panels separate, no universal warmgain or causeassigned.'}
(a/'summary.json').write_text(json.dumps(summary,indent=2)+'\n')
d=root/'IRs/data/prover-final-adopted';d.mkdir(exist_ok=True)
files={'summary.json':a/'summary.json','build.json':root/'.local/integrated-lazy-prover/manifest.json','cli-checks.json':a/'cli-checks.json','cli-report.json':a/'cli/report.json','cli-independent-verify.json':a/'cli-verify.stdout.json','cli-root-manifest.json':a/'root-manifest.json','large-root-manifest.json':a/'large-root-manifest.json','large-report.json':a/'large/report.json'}
for name,path in files.items():shutil.copyfile(path,d/name)
medians=' / '.join(f"{r['median_ms']/1000:.3f}"for r in rows)
ratios=' / '.join(f"{r['ratio_to_512']:.3f}×"for r in rows[1:])
table='\n'.join(f"| {r['copies']:,} | {r['summed_execution_gas']:,} | {r['median_ms']/1000:.3f} | {r['min_ms']/1000:.3f}–{r['max_ms']/1000:.3f} | {r['ratio_to_512']:.3f}× | {r['pcs_log']} |"for r in rows)
md=f'''# Final adopted EVM prover runtime

The maintained CLI at `2a06296d689ffed7d0a67c21280786a73e9f8431` produces its first proof in **{cli['prove_ms']:.1f} ms**, verifies against the independent typed claim in a separate process, and preserves the earlier proof bytes. On that same adopted source, post-initialization medians are **{medians} s** for 512 / 1,024 / 1,536 / 2,048 copies. All thirteen scaling proofs verify and reject the changed public coordinate; every saved proof matches the earlier integrated build exactly.

## Adopted implementation

The integrated path combines native field evaluation, sparse sibling folds, cached normalized support ranges, delayed Boolean expansion, the first packed Boolean message, fixed eight-lane source products, guarded weighted row scheduling, and parallel Boolean graph dependency levels. The final addition prepares immutable static maps only when a component is used. It compiles exactly the same channel rows, constants and ordered terms from the same key's normalized support. Later workloads can activate new components. No evaluated witness/challenge value is cached.

Production changes in the last slice are [map construction/access](https://github.com/morgana-gpt/zoltraak/blob/2a06296d689ffed7d0a67c21280786a73e9f8431/src/verifier/prover/tables.rs#L225-L263) and [fingerprint access](https://github.com/morgana-gpt/zoltraak/blob/2a06296d689ffed7d0a67c21280786a73e9f8431/src/verifier/prover/layer.rs#L273-L318). Both files exactly match independently reviewed core `f5a0db850380963e807107a6d73152caa1002ab4`; the seven other algorithm/oracle files exactly match the previous `1bb3017` integrated source. Public key identity, equations, transcript and parameters remain unchanged. Required inactive matrix recovery is retained. The EVM CLI selects parallel matrix levels; the generic Verifier default remains selected roots.

The [separate paired startup comparison](https://github.com/morgana-gpt/zoltraak/blob/6c8fb6ec2c1207737275e40fee97bffbedb67d20/IRs/Prover-lazy-component-maps-runtime.md#L15-L110) has 52 accepted proofs and 26 identical pairs. Cold 1× is 851.817 → 209.616 ms; cold 512× is 1,896.368 → 899.758 ms. Warm effects are mixed: original-panel 512× is **+4.71%**, while all five matched-gas medians decrease in their separate cohort. Those panels are not pooled or used to claim a uniform warm improvement. First measured storage rounds retain their incremental map-compilation costs.

## Maintained CLI check

The actual CLI uses its default matrix mode: `RCS_BOOLEAN_MATRIX_EVALUATION` is unset. It prepares 120 of 998 component maps. The scatter/map span is {cli['scatter_maps_ms']:.1f} ms, inside the {cli['prove_ms']:.1f} ms first proof. The earlier pre-lazy CLI smoke was 820.1 ms with a 676.0 ms scatter/map span. These are individual cold smoke samples; the separate paired candidate comparison above supplies controlled evidence.

Source compilation is {cli_report['compile_ms']/1000:.2f} s and key preparation is {cli['key_prepare_ms']/1000:.2f} s, separate reusable setup costs. Inclusive spans are not added. The CLI's own verification is {cli['verify_ms']:.1f} ms; separate independent-claim verification is {cli['independent_verify_ms']:.1f} ms. Proof SHA256 is `{cli['proof_sha256']}`. The build is native release across dependencies, with 24 backend workers and 48 Rayon threads. Native tool build and all-target BitZ checks pass.

## Scaling on the final adopted build

A new native executable links the frozen final library and the unchanged [cap-only caller](https://github.com/morgana-gpt/zoltraak/blob/3859db5cbc99547bf17c48fd2698c93284e207cb/benchmarks/workload-scaling-large/evm_workload_scaling.rs#L166-L198). One cold 1× invocation precedes three rotated measured samples per size. These are actual proofs, not an extrapolation from row counts.

| Copies | Summed execution gas | Median seconds | Full range | Relative to 512 | PCS log |
| ---: | ---: | ---: | ---: | ---: | ---: |
{table}

Twice, three times and four times the work take {ratios} the time. Matrix-evaluation medians stay {min(r['matrix_median_ms']for r in rows):.1f}–{max(r['matrix_median_ms']for r in rows):.1f} ms, with all samples {summary['large']['matrix_ms_all_sample_range'][0]:.1f}–{summary['large']['matrix_ms_all_sample_range'][1]:.1f} ms. This establishes the observed substantial-work scaling on this fixed program; four points are not a universal asymptotic guarantee. PCS-domain steps and the non-power-of-two case remain explicit.

The process runs alone under a 24 GiB address-space ceiling, after checking at least 32 GiB host memory is available. Peak RSS is {summary['large']['peak_process_rss_kib']/1024**2:.2f} GiB, a cumulative process high-water mark with all four packed workloads retained, not a separate peak for each case. The [previous 1bb scaling run](https://github.com/morgana-gpt/zoltraak/blob/5a1731f52ec5ef2aad57487736e9b25460174a69/IRs/Prover-final-large-scaling-measured.md#L1-L42) remains separate and is not relabelled as final-source data.

## Meaning and limits

A copy is the same admitted closed workload with reset private state, run/allocator origins and EVM warmth, and distinct public row addresses. One base message has 445 source visits, 17 Keccak permutations, 35 public rows and 14,749 execution gas. This is not a transaction batch, one larger EVM message or a block. Signed-transaction admission is excluded. Storage controls vary storage-key count while keeping a two-account world; they do not model a mainnet-sized account trie.

Source/key/profile/parameters remain fixed: 985 source components plus thirteen typed adapters, protocol 14, Ordinary Boolean, chunk 8, x/y maxima 24, z maximum 16, inverse-rate log 1. Input/output axes are 14/13. The old driver `baseline_commit` literal is historical metadata; actual runtime authority is the frozen build manifest and hashes, not that literal.

The known large fixed prover costs have been reduced: native dependencies recover the expected Keccak path, packed representations avoid dense Boolean expansion, balanced work ranges reduce long-component concentration, matrix levels lower the per-proof fixed matrix work to roughly 35 ms, and lazy static maps remove eager all-component first-proof compilation. Reusable key setup still costs about 20 s. Further RCS/opcode work remains shelved; this pass makes no new Lean EVM-equivalence claim.

## Retained evidence

[Summary and comparisons](data/prover-final-adopted/summary.json), [build hashes and link command](data/prover-final-adopted/build.json), [CLI manifest](data/prover-final-adopted/cli-root-manifest.json), [CLI report](data/prover-final-adopted/cli-report.json), [independent verification](data/prover-final-adopted/cli-independent-verify.json), [scaling command/resource cap](data/prover-final-adopted/large-root-manifest.json), and [all scaling records](data/prover-final-adopted/large-report.json) retain raw values and provenance. All thirteen old/new proof comparisons and eight header/statement comparisons pass. No binaries, generated circuit/witness files or proofs are committed; their original local files and all historical builds remain preserved.
'''
(root/'IRs/Prover-final-adopted-runtime.md').write_text(md)
print(json.dumps({'rows':rows,'cli':cli,'peak_rss_gib':summary['large']['peak_process_rss_kib']/1024**2},indent=2))
