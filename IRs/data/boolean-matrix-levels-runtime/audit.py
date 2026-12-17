"""Saved JSON/hash audit only: never invokes a compiler, key or verifier."""
from pathlib import Path
from collections import defaultdict
import csv, hashlib, json, math, statistics, subprocess

BASE = Path('/home/codex/work/evm-message-proof-artifacts')
PANEL = BASE / 'boolean-matrix-levels-runtime'
OUT = BASE / 'boolean-matrix-levels-independent-audit'
REPO = Path('/home/codex/work/lean-agents/copy-opcodes')
MODES = ['selected', 'serial', 'parallel']
COPIES = [1, 2, 3, 4, 64, 512]
MARKER = 0x45564D4D53475031

def load(p): return json.loads(Path(p).read_text())
def record(p):
    p = Path(p)
    with p.open('rb') as f: digest = hashlib.file_digest(f, 'sha256').hexdigest()
    return {'path': str(p), 'bytes': p.stat().st_size, 'sha256': digest}
def dump(name, value): (OUT / name).write_text(json.dumps(value, indent=2) + '\n')
def csv_write(name, rows):
    with (OUT / name).open('w', newline='') as f:
        writer = csv.DictWriter(f, list(rows[0]), lineterminator='\n')
        writer.writeheader(); writer.writerows(rows)
def llf(value): return [(value >> (64*i)) & ((1 << 64)-1) for i in range(4)]
def number(limbs): return sum(v << (64*i) for i, v in enumerate(limbs))

# Independently construct this literal typed boundary; do not call the Rust normalizer.
def boundary(claim):
    a = claim['admission']; e = a['environment']; run = a['run']; gen = a['generation']
    data = bytes(a['input']['bytes']); inp = a['input']; origin = a['caller'] + [0]
    initial = [[89, run, gen, a['initial_clock'], {'call': 0, 'create': 1}[a['kind']]] + a['caller'] + a['target'] + a['value'] + [a['gas'], inp['owner'], inp['offset'], len(data)]]
    context = [origin, e['gas_price'], e['coinbase'] + [0], e['timestamp'], e['block_number'], e['previous_randao'], e['gas_limit'], e['chain_id'], e['base_fee'], e['blob_base_fee'], [len(e['blob_hashes']), 0, 0, 0]]
    initial += [[90, run] + [v for word in context for v in word]]
    initial += [[101, 0, ns, run, gen] for ns in [12, 13, 14]]
    initial += [[101, 1, 14, run, gen] + owner + [0]*4 for owner in sorted(a['warm_accounts'], key=lambda v: tuple(reversed(v)))]
    initial += [[101, 1, 13, run, gen] + row['owner'] + row['slot'] for row in sorted(a['warm_slots'], key=lambda v: tuple(reversed(v['owner'])) + tuple(reversed(v['slot'])))]
    words = {}
    for i, byte in enumerate(data):
        at = inp['offset'] + i; words.setdefault(at // 32, bytearray(32))[at % 32] = byte
    initial += [[101, 2, run, inp['owner'], index] + llf(int.from_bytes(word, 'big')) for index, word in sorted(words.items())]
    current = number(e['block_number']); hashes = {number(row['number']): row['hash'] for row in e['block_hashes']}
    initial += [[101, 3, 18, run] + llf(current - distance) + hashes.get(current-distance, [0]*4) for distance in range(1, min(256, current)+1)]
    initial += [[101, 3, 19, run, index, 0, 0, 0] + word for index, word in enumerate(e['blob_hashes'])]
    initial += [[100, run, gen] + claim['old_root'] + claim['new_root'], [27, claim['initial_next_owner']]]
    s = claim['expected']['summary']
    final = [[95, run, s['status'], s['unused_gas'], s['refund_bits'], s['output_size']] + s['output_hash'] + [s['log_count']]]
    for event in claim['expected']['events']:
        final += [[96, run, event['index']] + event['address'] + [event['topic_count']] + [v for topic in event['topics'] for v in topic] + [event['data_length']] + event['data_hash']]
    final += [[27, claim['final_next_owner']]]
    return initial, final

def schema(direction, row):
    tag = row[0]
    if direction == 1: return {27: 9, 95: 10, 96: 11}[tag]
    if tag != 101: return {27: 0, 89: 1, 90: 2, 100: 3}[tag]
    return {0: 4, 2: 7, 3: 8}.get(row[1], 5 if row[2] == 14 else 6)

OUT.mkdir(exist_ok=True)
root_manifest = load(PANEL / 'root-manifest.json'); build = root_manifest['candidate_manifest']
assert record(root_manifest['manifest_path'])['sha256'] == root_manifest['manifest_sha256']
assert load(root_manifest['manifest_path']) == build
expected_records = {}
def gather(value):
    if isinstance(value, dict):
        if {'path', 'sha256'} <= value.keys(): expected_records[value['path']] = value
        for item in value.values(): gather(item)
    elif isinstance(value, list):
        for item in value: gather(item)
gather(build); gather(root_manifest['inputs'])
frozen = []
for path, expected in expected_records.items():
    actual = record(path)
    assert actual['sha256'] == expected['sha256'], path
    if 'bytes' in expected: assert actual['bytes'] == expected['bytes'], path
    frozen.append(actual)
assert all(path in expected_records for path in root_manifest['verified_manifest_entries'])
fp_path = Path(build['runtime_library']['path']).parent.parent / '.fingerprint' / 'rcs-2d663663877bfe98/lib-rcs.json'
assert load(fp_path) == build['runtime_fingerprint']

reports = {mode: load(PANEL / mode / 'report.json') for mode in MODES}
matched = ['all_components','backend_threads','baseline_commit','input_bits','log_inv_rate','measured_rounds','multipliers','output_bits','profile','program_id','protocol_version','rayon_num_threads_env','rusage_scope','scope','source_components','source_width','tuple_words','validation']
for mode in MODES[1:]:
    for field in matched: assert reports['selected'][field] == reports[mode][field], (mode, field)
assert reports['selected']['all_components'] == 998 and reports['selected']['source_components'] == 985
assert reports['selected']['backend_threads'] == 24 and reports['selected']['rayon_num_threads_env'] == '48'
assert reports['selected']['multipliers'] == COPIES and reports['selected']['measured_rounds'] == 3
assert reports['selected']['matrix_plan'] is None
assert reports['serial']['matrix_plan'] == reports['parallel']['matrix_plan'] == {'capacity_bytes': 14600176, 'closure_nodes': 646960, 'factor_descriptors': 715, 'factor_occurrences': 354154, 'levels': 29, 'roots': 2665, 'widest_level': 57093}

claim = load(root_manifest['inputs'][2]['path']); witness = load(root_manifest['inputs'][1]['path'])
assert witness['claim'] == claim and len(witness['frames']) == 985
base = load(PANEL / 'selected/1x-statement.json')
counts = [len(rows) for rows in witness['frames']] + [1] + [0]*12
public = []
for direction, rows in enumerate(boundary(claim)):
    for row in rows:
        counts[986 + schema(direction, row)] += 1
        padded = row + [0]*(52 - len(row))
        public.append([direction] + padded[:6] + [MARKER] + padded[6:])
assert len(public) == 35 and sum(counts[:985]) == 445
assert base == dict(counts=counts, public_input=[], initial_ram=[], final_ram=[], read_once=public, log_inv_rate=1)

schedule = [('warmup', 1)] + [(f'round{r+1}', COPIES[(i+r)%6]) for r in range(3) for i in range(6)]
proof_rows=[]; artifact_rows=[]; runs=[]; ranges=[]; setup=[]; comparisons=[]
phase_names = sorted({name for report in reports.values() for run in report['runs'] for name in run['phase_profile']})
metrics = ['prove_ms','verify_ms','pack_ms','max_rss_kib'] + phase_names + ['rusage_user_ms','rusage_system_ms']
for mode, report in reports.items():
    directory = PANEL / mode
    assert report['matrix_mode'] == mode
    assert report['runs'] == load(directory/'runs.json') and report['validation'] == load(directory/'validation.json')
    assert [(r['round'], r['copies']) for r in report['runs']] == schedule
    setup.append({'mode':mode,'compile_ms':report['compile_ms'],'key_prepare_ms':report['key_prepare_ms'],'plan_construction_ms':report['setup_phase_profile'].get('Boolean matrix level plan construction',[0,None])[1],'plan_capacity_bytes':(report['matrix_plan'] or {}).get('capacity_bytes',0),'process_peak_rss_kib':max(r['max_rss_kib'] for r in report['runs'])})
    for c, v in zip(COPIES, report['validation']):
        assert v['copies'] == c and v['anchor_visits'] == 1
        for name, expected in {'source_visits':445*c,'total_visits':480*c+1,'public_rows':35*c,'adapter_visits':35*c+1,'frame_words':15228*c+1,'keccak_permutations':17*c,'boolean_rows':293098*c,'boolean_terms':1811850*c,'port_words':34038*c+2}.items(): assert v[name] == expected, (mode,c,name)
        assert v['local_equations'] and v['full_integer_multiset_balance'] and v['changed_public_row_rejected']
        assert v['duplicate_public_addresses_rejected'] == (c>1)
        st = load(directory/f'{c}x-statement.json'); h = load(directory/f'{c}x-header.json')
        expected = dict(base); expected['counts'] = [1 if i==985 else n*c for i,n in enumerate(base['counts'])]; expected['read_once'] = public*c
        assert st == expected
        assert h['final_times'] == [] and h['instance_bits'] == (max(st['counts'])-1).bit_length()
        assert h['word_bits'] == (15653*c).bit_length()
        for tile in h['tiles']:
            assert st['counts'][tile['component']] >> tile['instance_bits'] & 1
            assert tile['local']['offset'] % (1 << tile['local']['free_bits']) == 0
        for kind in ['header','statement']: artifact_rows.append(dict(mode=mode,copies=c,kind=kind,**record(directory/f'{c}x-{kind}.json')))
    saved=defaultdict(list)
    for r in report['runs']:
        c=r['copies']; name=f"{r['round']}-{c}x-proof.bin"; p=directory/name; data=p.read_bytes()
        assert r['accepted'] is True and r['changed_statement_rejected'] is True
        assert len(data) == r['proof_bytes'] and r['tiles'] == len(load(directory/f'{c}x-header.json')['tiles'])
        assert r['packed_words'] == 15653*c+1
        h=load(directory/f'{c}x-header.json'); stack=max(h['word_bits'],16); lane=1<<(stack-6)
        pcs={'header_word_bits':h['word_bits'],'header_domain_words':1<<h['word_bits'],'pcs_stack_log':stack,'pcs_domain_words':1<<stack,'initial_folding_factor':6,'lane_words':lane,'written_lanes':data[-1],'written_words':data[-1]*lane}
        assert r['pcs'] == pcs and data[-1] == math.ceil(r['packed_words']/lane)
        proof_rows.append(dict(mode=mode,copies=c,round=r['round'],**record(p),accepted_reported=True,changed_statement_rejected_reported=True))
        row=dict(mode=mode,copies=c,round=r['round'],prove_ms=r['prove_ms'],verify_ms=r['verify_ms'],pack_ms=r['pack_ms'],max_rss_kib=r['max_rss_kib'],proof_bytes=len(data))
        for metric in phase_names: row[metric]=r['phase_profile'].get(metric,[0,None])[1]
        row.update(rusage_user_ms=r['rusage']['user_ms'],rusage_system_ms=r['rusage']['system_ms'])
        runs.append(row); saved[c].append(data)
    assert len(list(directory.glob('*-proof.bin'))) == 19
    assert all(all(v == values[0] for v in values) for values in saved.values())
    for c in COPIES:
        measured=[r for r in runs if r['mode']==mode and r['copies']==c and r['round']!='warmup']
        assert len(measured)==3
        for metric in metrics:
            values=[r[metric] for r in measured if r[metric] is not None]
            ranges.append(dict(mode=mode,copies=c,metric=metric,samples=len(values),min_value=min(values) if values else None,median_value=statistics.median(values) if values else None,max_value=max(values) if values else None,samples_values=json.dumps(values),unit='KiB' if metric=='max_rss_kib' else 'ms'))
    artifact_rows += [dict(mode=mode,copies=0,kind=name,**record(directory/name)) for name in ['report.json','runs.json','validation.json']]

for mode in MODES[1:]:
    for c in COPIES:
        for kind in ['header','statement']: assert (PANEL/'selected'/f'{c}x-{kind}.json').read_bytes()==(PANEL/mode/f'{c}x-{kind}.json').read_bytes()
    for round_, c in schedule:
        name=f'{round_}-{c}x-proof.bin'; a=(PANEL/'selected'/name).read_bytes(); b=(PANEL/mode/name).read_bytes(); assert a==b
        comparisons.append(dict(mode=mode,file=name,sha256=hashlib.sha256(a).hexdigest()))
parity=load(PANEL/'root-parity.json')
assert parity['unique_actual_proofs']==57 and parity['all_accepted_and_changed_coordinate_rejected']
assert parity['identical_comparisons']==comparisons

table={(r['mode'],r['copies'],r['metric']):r for r in ranges}
def median(mode,c,metric): return table[mode,c,metric]['median_value']
summary=[]
for c in COPIES:
    row={'copies':c}
    for mode in MODES:
        for label,metric in [('prove','prove_ms'),('inactive','Contraction inactive matrices'),('level_wall','Boolean matrix level evaluation'),('level_nodes','Boolean matrix level nodes'),('scatter','Boolean matrix level scatter'),('factor','Boolean matrix factor preparation'),('source_fold','Contraction source folds'),('common','Tiled common quadratic layer')]: row[f'{mode}_{label}_median_ms']=median(mode,c,metric)
    for mode in MODES[1:]:
        row[f'{mode}_prove_delta_ms']=median(mode,c,'prove_ms')-median('selected',c,'prove_ms')
        row[f'{mode}_prove_delta_percent']=100*(median(mode,c,'prove_ms')/median('selected',c,'prove_ms')-1)
    summary.append(row)

# Historical separate-binary default reference: not another controlled arm.
prior_dir=BASE/'boolean-fixed-xor-paired'; prior_manifest=load(prior_dir/'root-manifest.json')['candidate_manifest']; prior=load(prior_dir/'original-candidate/report.json')
for field in matched: assert prior[field] == reports['selected'][field], field
fa=prior_manifest['runtime_fingerprint']; fb=build['runtime_fingerprint']
dep=lambda f:{row[1]:row[3] for row in f['deps']}
olddeps,newdeps=dep(fa),dep(fb)
reference=[]
for c in COPIES:
    old=statistics.median(r['prove_ms'] for r in prior['runs'] if r['copies']==c and r['round']!='warmup')
    now=median('selected',c,'prove_ms')
    reference.append(dict(copies=c,previous_composition_median_ms=old,new_selected_control_median_ms=now,delta_ms=now-old,delta_percent=100*(now/old-1)))
changed_sources=subprocess.check_output(['git','diff','--name-only',prior_manifest['core_commit'],build['core_commit'],'--','src'],cwd=REPO,text=True).splitlines()
audit={'result':'PASS','recommendation':'PENDING_STORAGE_AND_SELECTION_CONTROLS','scope':'Static saved JSON/hash audit only. No compiler, key setup, oracle, proof generation or cryptographic re-verification invoked.','unique_actual_runs':57,'accepted_flags':57,'changed_statement_rejected_flags':57,'selected_vs_serial_exact_comparisons':19,'selected_vs_parallel_exact_comparisons':19,'within_mode_all_samples_identical':True,'header_families_identical_across_modes':6,'statement_families_identical_across_modes':6,'base_public_statement_independently_reconstructed_from_claim_and_frame_counts':True,'header_replay_scope':'Counts/instance bits, reported packed-width word bits, dyadic tile membership/alignment, PCS lane metadata and cross-mode exact files checked. No fresh key-based full header construction.','manifest_records_rehashed':len(frozen),'build_manifest_matches':True,'core_commit':build['core_commit'],'executable_sha256':build['harnesses']['e16']['executable']['sha256'],'program_id':reports['selected']['program_id'],'matched_metadata_fields':matched,'setup':setup,'summary':summary,'default_reference':{'scope':'Prior separately built/past-timed composition reference only; not part of 57 runs or 38 comparisons.','core_commit':prior_manifest['core_commit'],'report':record(prior_dir/'original-candidate/report.json'),'fingerprint_equal_fields':{k:fa[k]==fb[k] for k in fa},'different_dependency_fingerprints':[k for k in olddeps if olddeps[k]!=newdeps[k]],'changed_src_files':changed_sources,'summary':reference},'caveats':['Acceptance and negative rejection are saved harness decisions, not independent cryptographic re-verification.','Negative check flips the first public read-once packet tag89 to88, not an independently changed semantic storage root or output.','57 unique proofs include three warmups; medians/ranges use18 measured proofs per mode. Selected proofs are reused in38 comparisons, not counted twice.','Modes run as separate ordered processes; sizes rotate within each of three rounds. Three samples provide descriptive ranges, not confidence bounds.','All three modes use one executable/library/fingerprint; only explicit caller configuration differs. Prior historical references use different executables/build paths and three local dependency fingerprints.','baseline_commit report literal is historical; use manifest core_commit for runtime provenance.','Plan preparation is included in setup, not prove_ms. Cache capacity excludes temporary construction buffers and the containing OnceLock.','Phase spans nest; per-level node/scatter totals are sums over sequential levels. They must not be added to their enclosing wall span.','Process max RSS is a lifetime high-water mark, not per-proof allocation.','All-root Boolean selection amplification remains key/selection-dependent; generic storage controls and adoption remain pending.','Closed PermCS repetition repeats run/state/allocator origins; this is not a transaction batch, block, or larger single EVM message.']}
dump('audit.json',audit);dump('frozen-files.json',frozen)
csv_write('summary.csv',summary);csv_write('ranges.csv',ranges);csv_write('runs.csv',runs);csv_write('proof-files.csv',proof_rows);csv_write('artifact-files.csv',artifact_rows);csv_write('setup.csv',setup);csv_write('default-reference.csv',reference)
print(json.dumps({'result':'PASS','runs':57,'comparisons':len(comparisons),'frozen_files':len(frozen),'summary':summary},indent=2))
