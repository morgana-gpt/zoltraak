#!/usr/bin/env python3
"""Include actual grouping/bridge sources against a frozen graph; dense oracle only."""
import argparse
import hashlib
import json
import os
from pathlib import Path
import resource
import subprocess

parser = argparse.ArgumentParser(description=__doc__)
parser.add_argument('runtime_manifest', type=Path)
parser.add_argument('fresh_output', type=Path)
args = parser.parse_args()
root = Path(__file__).resolve().parents[2]
out = args.fresh_output.resolve()
out.mkdir(parents=True, exist_ok=False)
runtime = json.loads(args.runtime_manifest.read_text())


def sha(path):
    return hashlib.sha256(Path(path).read_bytes()).hexdigest()


for entry in runtime['libraries']:
    assert sha(entry['frozen']) == entry['sha256'], entry
libs = {entry['target']: entry['frozen'] for entry in runtime['libraries']}


def item(source, marker):
    begin = source.index(marker)
    brace = source.index('{', begin)
    depth, end = 1, brace + 1
    while depth:
        depth += (source[end] == '{') - (source[end] == '}')
        end += 1
    return source[begin:end]


path = root / 'src/word_chiplets'
image = '#[derive(Clone, Debug)]\n' + item((path / 'factored.rs').read_text(), 'pub enum ImageTerm')
scalar_product = item((path / 'matrix.rs').read_text(), 'pub(super) fn multiply_extension_word')
source = '''pub use rcs::{E,K,Error,ErrorPath,ErrorType,Result,description};
pub mod word_chiplets {
 pub use rcs::word_chiplets::{dyadic,functional,repeated_map,tiling,protocol};
 pub mod matrix {pub use rcs::word_chiplets::matrix::MatrixPullback;use crate::E;
''' + scalar_product + '\n}\n'
for name in ['weight_table', 'bit_bridge']:
    source += f' #[path="{path / (name + ".rs")}"] pub mod {name};\n'
source += '''pub mod factored {use crate::E;use super::{bit_bridge::WordFunctional,
 functional::Rank1Term,tiling::ChipletId};\n''' + image + '\n}\n'
source += f' #[path="{path / "repeated_adjoint.rs"}"] pub mod repeated_adjoint;\n'
source += '''pub fn run_adjoint(map:&repeated_map::RepeatedMap,routing:&[(tiling::ChipletId,usize)],
 shapes:&[dyadic::DyadicChipletShape],terms:&[factored::ImageTerm])
 ->crate::Result<(matrix::MatrixPullback,repeated_adjoint::RepeatedAdjointProfile)> {
 let routes=routing.iter().map(|&(chiplet,first)|repeated_adjoint::RepeatedRouting{chiplet,first}).collect::<Vec<_>>();
 repeated_adjoint::pullback(map,&routes,shapes,terms)
 }
}
mod cases {\n'''
source += (root / 'benchmarks/word-chiplets/column_grouping_check.rs').read_text()
source += '\n}\nfn main(){cases::run().unwrap();}\n'
(out / 'standalone.rs').write_text(source)
manifest = {
    'scope': __doc__,
    'source_commit': subprocess.check_output(['git', 'rev-parse', 'HEAD'], cwd=root, text=True).strip(),
    'reference_manifest': str(args.runtime_manifest.resolve()),
    'reference_manifest_sha256': sha(args.runtime_manifest),
    'library_hashes_checked': len(runtime['libraries']),
    'source_sha256': {name: sha(path / (name + '.rs')) for name in
                      ['bit_bridge', 'weight_table', 'repeated_adjoint', 'repeated_column_groups', 'matrix', 'factored']},
    'oracle_sha256': sha(root / 'benchmarks/word-chiplets/column_grouping_check.rs'),
    'standalone_sha256': sha(out / 'standalone.rs'),
    'plumbing': 'Exact candidate modules; actual ImageTerm declaration and scalar-product body extracted; public data types re-exported from frozen library.',
    'runs': [],
}


def limits():
    resource.setrlimit(resource.RLIMIT_AS, (24 << 30, 24 << 30))


for mode in ['native', 'portable']:
    command = ['rustc', '--edition=2024', '-C', 'opt-level=3', '-C', 'target-cpu=native', str(out / 'standalone.rs')]
    if mode == 'native':
        command += ['--cfg', 'feature="prover"']
    for alias, target in [('rcs', 'rcs'), ('serde', 'serde'), ('serde_json', 'serde_json'),
                          ('primitives', 'experimental_primitives'), ('parallel', 'experimental_parallel'),
                          ('tracing', 'tracing'), ('leanvm_verifier', 'verifier')]:
        command += ['--extern', f'{alias}={libs[target]}']
    for directory in sorted({str(Path(value).parent) for value in libs.values()}):
        command += ['-L', f'dependency={directory}']
    command += ['-o', str(out / mode)]
    built = subprocess.run(command, stdout=subprocess.PIPE, stderr=subprocess.STDOUT, text=True)
    (out / f'{mode}-build.log').write_text(built.stdout)
    record = {'mode': mode, 'compile': command, 'compile_returncode': built.returncode}
    manifest['runs'].append(record)
    (out / 'manifest.json').write_text(json.dumps(manifest, indent=2) + '\n')
    assert built.returncode == 0, built.stdout
    with (out / f'{mode}.log').open('w') as log:
        child = subprocess.Popen([str(out / mode)], stdout=log, stderr=subprocess.STDOUT,
                                 env={**os.environ, 'RAYON_NUM_THREADS': '4'}, preexec_fn=limits)
        try:
            _, status, usage = os.wait4(child.pid, 0)
            child.returncode = os.waitstatus_to_exitcode(status)
        finally:
            if child.returncode is None:
                child.terminate()
                child.wait()
    record.update(returncode=child.returncode, peak_rss_kib=usage.ru_maxrss,
                  executable_sha256=sha(out / mode), output_sha256=sha(out / f'{mode}.log'))
    (out / 'manifest.json').write_text(json.dumps(manifest, indent=2) + '\n')
    assert child.returncode == 0, (out / f'{mode}.log').read_text()
    record['result'] = json.loads((out / f'{mode}.log').read_text())
    (out / 'manifest.json').write_text(json.dumps(manifest, indent=2) + '\n')
    print(mode, json.dumps(record['result']), flush=True)
