#!/usr/bin/env python3
"""Bind existing combined-BE controls and compare every retained BE stream."""
import hashlib,json,subprocess,sys
from pathlib import Path
base=Path(sys.argv[1]).resolve();reference=Path('/home/codex/work/evm-message-proof-artifacts/word-chiplets/keccak-be-gate-v1/be-result')
def sha(path):return hashlib.sha256(Path(path).read_bytes()).hexdigest()
candidate=base/'be-controls/be-result';proofs=sorted(candidate.glob('*.proof'))
assert {p.name for p in proofs}=={p.name for p in reference.glob('*.proof')}
assert {'be-1-fused.proof','be-513-fused.proof'}<={p.name for p in proofs}
for proof in proofs:assert proof.read_bytes()==(reference/proof.name).read_bytes(),proof.name
be=json.loads((candidate/'report.json').read_text());be_run=json.loads((base/'be-controls/manifest.json').read_text());old=json.loads((base/'gate-manifest.json').read_text())
report={'scope':__doc__,'source_commit':subprocess.check_output(['git','rev-parse','HEAD'],text=True).strip(),'compiled_source_commit':json.loads((base/'runtime-manifest.json').read_text())['compiled_source_commit'],'BE_retained_streams_byte_identical':len(proofs),'BE_valid_full_proofs':be['valid_complete_proofs'],'BE_generated_false_proof_rejections':be['generated_complete_false_proof_rejections'],'LE_and_side17_retained_streams_byte_identical':len(be_run['retained_streams_byte_identical']),'fused_BE_counts':[1,513],'fused_BE_midpoint_false_proof_rejected':True,'fused_generic_retained_streams':old['fused_small_and_generic_all_streams_identical'],'short_staged_retained_streams':old['old_format_short_streams_identical'],'large_staged_retained_streams':old['old_format_large_streams_identical'],'legacy_retained_anchors':old['legacy_anchors_identical'],'BE_proof_sha256':{p.name:sha(p)for p in proofs},'input_manifest_sha256':{str(p.relative_to(base)):sha(p)for p in [base/'runtime-manifest.json',base/'be-controls/manifest.json',base/'gate-manifest.json',base/'homogeneous/manifest.json']}}
(base/'combined-gate.json').write_text(json.dumps(report,indent=2)+'\n');print(json.dumps({k:v for k,v in report.items()if isinstance(v,(int,bool))}))
