#!/usr/bin/env python3
"""Bounded indexed witness regression for the historical Shanghai pilot; not Osaka."""
import argparse
import ctypes
import json
import os
from pathlib import Path
import resource
import signal
import subprocess
import time

from tx29_message_run import ROOT, SOURCE_SHA, digest, interrupted

CORE_SOURCE = '40975fb1eab0be883f924073c25b926482462bd1'
RUNTIME_SHA = '91fd0b95e9f1ec2d7df3af3b3f99cdfd4b687f847031db9b2f3a0c8738040c48'
PARENT_RUNTIME = Path('/home/codex/work/evm-message-proof-artifacts/block-path/message-runtime-v1/runtime-manifest.json')
EXP_CORE_SOURCE = 'a2f4acc32abbbd20f17b0a5a070c1062bb5736a4'
EXP_RUNTIME_SHA = '7ca9da744985fc609aee706a8e3c717ef1ea870f66705b07e05ebf6421e52eb9'
EXP_API_COMMIT = 'b852ad36e1dc1cc22a50cdca0db69bcda974ebf8'
EXP_API_SHA = {
    'src/programs/evm/exponentiation.rs': '2a24e937e2dfaa80a28385bd51c5d221ce8a4816405362a53cb964db68534348',
    'src/programs/evm/message_plan.rs': '458771796203ea9794a175cbaa6b65e4230a9a5874b0aaa641d407a8e7243bdf',
}
EXP_COMPATIBILITY_EVIDENCE = dict(
    path='/home/codex/work/evm-message-proof-artifacts/block-path/message-exp-runtime-compatibility-v1/manifest.json',
    sha256='0e8efdaec6375d553ceeeaef988569cd7c8412ccb858375bc45c5f7e82c3ecb5')
ALIASES = {'rcs': 'rcs', 'parallel': 'experimental_parallel',
           'serde': 'serde', 'serde_json': 'serde_json', 'sha2': 'sha2'}
RESOLVER_SHA = '1ed5e6798b71f44ac33b26407b9e7b4b51f9782daa0573b944c54edbfd1ba421'
WORKER_SHA = 'c56dc2f691db74c406133ccf0dc8a92bf71b1d5b081e48cc0e3e53a625dce7ff'
WORKER_NAME = 'native_ecrecover_success_aligned128_v1'
GUARDED_SHA = 'b97ccaaf7919986f81a8808a50f5c40df53d86291fb5ca93d2bd71ecb70b7322'
GUARD_MANIFEST_SHA = 'ed630852f5ca4dcf9fb1fb47e34dbe61ce4e4ddc02365be2640e9c16e28c469f'
HELPERS = ('tx0_entry_prefix.rs', 'tx0_root_prelude.rs', 'component_inputs.rs',
    'tx0_hash_fragment.rs', 'tx0_journal_declarations.rs', 'tx0_copy_fragment.rs',
    'tx0_return_fragment.rs', 'tx0_exp_power_two.rs', 'tx0_root_completion.rs',
    'tx0_message_claim.rs', 'message_root_prelude.rs', 'message_claim.rs',
    'message_empty_transfer.rs', 'message_native_fragment.rs', 'message_exp_fragment.rs',
    'message_empty_root.rs', 'tx29_message_plan.rs')


def require(condition, reason):
    if not condition:
        raise ValueError(reason)


def pin(path, expected=None):
    path = Path(path).resolve()
    actual = digest(path)
    require(expected is None or actual == expected, f'Hash mismatch: {path}')
    return dict(path=str(path), sha256=actual, bytes=path.stat().st_size)


def checked_source(args):
    actual = pin(args.source, getattr(args, 'source_sha256', None))
    exported_sha = SOURCE_SHA
    if args.source_manifest:
        pin(args.source_manifest, getattr(args, 'source_manifest_sha256', None))
        exported = json.loads(args.source_manifest.read_bytes())
        require(exported['completed'] and exported['base_sha256'] == SOURCE_SHA
            and exported['same_names_order_and_abi'] and exported['raw_components'] == 855
            and exported['changed_components'] == [{'id': 301, 'name': 'call_resolve_target'}],
            'Resolver export provenance/ABI mismatch')
        exported_sha = exported['output_sha256']
        require(exported_sha == RESOLVER_SHA, 'Unreviewed resolver export')
    if getattr(args, 'guard_manifest', None):
        require(args.source_manifest and args.guard_manifest_sha256
            and args.source_sha256 and args.source_manifest_sha256,
            'Guarded source requires explicit reviewed source/export/guard hashes')
        require(args.source_sha256 == GUARDED_SHA
            and args.guard_manifest_sha256 == GUARD_MANIFEST_SHA,
            'Guarded source is outside the root-reviewed corrected profile')
        pin(args.guard_manifest, args.guard_manifest_sha256)
        guard = json.loads(args.guard_manifest.read_bytes())
        require(guard['original_json_sha256'] == exported_sha
            and guard['restricted_json_sha256'] == actual['sha256']
            and guard['original_lean_definitions'] == 855
            and guard['historical_linked_definitions'] == 897
            and guard['appended_worker_index'] == 897
            and guard['appended_worker_name'] == WORKER_NAME
            and guard['requires_compiler_entrypoint'] == 'circuit::compile_with_appended_workers'
            and guard['original_ids_ports_calls_return_arities_preserved'] is True,
            'Guarded source manifest relationship/ABI mismatch')
    else:
        require(actual['sha256'] == exported_sha, 'Source does not match historical/reviewed export')
    return actual


def checked_worker(path, expected):
    require(path is not None and expected == WORKER_SHA, 'Explicit reviewed worker pin required')
    info = pin(path, expected)
    workers = json.loads(Path(path).read_bytes())
    require(len(workers) == 1 and workers[0]['name'] == WORKER_NAME,
        'Worker file does not contain the single reviewed appended worker')
    return info


def runtime_identity(manifest_sha):
    if manifest_sha == RUNTIME_SHA:
        return dict(manifest_sha256=manifest_sha, core_source=CORE_SOURCE,
            role='archived producer provenance; current EXP driver cannot use this API')
    require(manifest_sha == EXP_RUNTIME_SHA, 'Runtime is outside the exact old91/new-EXP allowlist')
    pin(EXP_COMPATIBILITY_EVIDENCE['path'], EXP_COMPATIBILITY_EVIDENCE['sha256'])
    gate = json.loads(Path(EXP_COMPATIBILITY_EVIDENCE['path']).read_bytes())
    require(gate['completed'] is True and gate['all_started_children_reaped'] is True
        and gate['build_source_commit'] == EXP_CORE_SOURCE
        and gate['runtime']['sha256'] == EXP_RUNTIME_SHA
        and gate['source']['sha256'] == GUARDED_SHA and gate['worker']['sha256'] == WORKER_SHA
        and all(gate[field] is True for field in ('same_key_digest', 'exact_old_proof_accepted',
            'altered_claim_rejected', 'same_public_statement')),
        'Exact independent fixed-key/old-proof compatibility gate differs')
    return dict(manifest_sha256=manifest_sha, core_source=EXP_CORE_SOURCE,
        role='current EXP recipe driver', reviewed_api_commit=EXP_API_COMMIT,
        fixed_program_compatibility_evidence=EXP_COMPATIBILITY_EVIDENCE)


def checked_runtime(path, *, current_driver=True):
    """Two exact reviewed libraries; old91 is only retained producer provenance."""
    identity = runtime_identity(digest(path))
    require(not current_driver or identity['manifest_sha256'] == EXP_RUNTIME_SHA,
        'Current EXP driver requires the explicitly selected new EXP runtime; old91 is provenance only')
    runtime = json.loads(Path(path).read_bytes())
    core = identity['core_source']
    require(runtime['completed'] and runtime['source_commit'] == core
        and runtime['compiled_source_commit'] == core and len(runtime['libraries']) == 92,
        'Runtime source mismatch')
    pin(PARENT_RUNTIME, RUNTIME_SHA)
    parent = json.loads(PARENT_RUNTIME.read_bytes())
    require(parent['completed'] and parent['source_commit'] == parent['compiled_source_commit'] == CORE_SOURCE
        and len(parent['source_sha256']) == 217 and len(parent['libraries']) == 92,
        'Frozen parent source/library population differs')
    parent_sources = parent['source_sha256']
    exp_sources = dict(parent_sources, **EXP_API_SHA)
    expected_sources = parent_sources if core == CORE_SOURCE else exp_sources
    require(runtime['source_sha256'] == expected_sources, 'Runtime has unreviewed core source bytes')
    paths = subprocess.check_output(['git', 'ls-files', '--', 'src'], cwd=ROOT, text=True).splitlines()
    require(sorted(paths) == sorted(parent_sources), 'Current core source file set differs from frozen217')
    actual_sources = {relative: digest(ROOT / relative) for relative in paths}
    allowed_sources = (exp_sources,) if current_driver else (parent_sources, exp_sources)
    require(actual_sources in allowed_sources,
        'Current core source differs from the exact reviewed API/parent source maps')
    if core == EXP_CORE_SOURCE:
        require(runtime['parent_runtime_sha256'] == runtime['dependency_manifest_sha256'] == RUNTIME_SHA
            and runtime['parent_runtime_source'] == runtime['dependency_reference_source'] == CORE_SOURCE
            and runtime['reviewed_api_commit'] == EXP_API_COMMIT
            and runtime['source_changes'] == {path: dict(before=parent_sources[path], after=sha)
                for path, sha in EXP_API_SHA.items()}
            and runtime['compiler_provenance_checked'] is True
            and runtime['all_children_reaped'] is True,
            'New EXP runtime provenance differs from the reviewed API-only build')
        for field in ('compiler_environment', 'dependency_tree_invariants', 'direct_aliases', 'rustflags'):
            require(runtime[field] == parent[field], f'New runtime changed {field}')
        # Only frozen locations change when the same91 dependencies are hardlinked.
        dependencies = lambda manifest: [
            {key: value for key, value in record.items() if key != 'frozen'}
            for record in manifest['libraries'] if record['target'] != 'rcs']
        require(len(dependencies(runtime)) == 91 and dependencies(runtime) == dependencies(parent),
            'New runtime changed the frozen91 dependencies')
    libraries = {}
    for record in runtime['libraries']:
        pin(record['frozen'], record['sha256'])
        if record['target'] in ALIASES.values():
            require(record['target'] not in libraries, 'Ambiguous runtime library')
            libraries[record['target']] = Path(record['frozen'])
    require(set(libraries) == set(ALIASES.values()), 'Missing runtime libraries')
    return runtime, libraries


def checked_runtime_origin(origin):
    """Verify a saved producer's exact manifest, not a checkpoint acceptance flag."""
    info = origin['runtime_manifest']
    pin(info['path'], info['sha256'])
    identity = runtime_identity(info['sha256'])
    require(origin['core_source'] == identity['core_source'], 'Producer core/runtime identity differs')
    checked_runtime(info['path'], current_driver=False)
    return dict(runtime_manifest=pin(info['path'], info['sha256']), core_source=identity['core_source'])


def require_fixed_runtime_scope(source_sha, worker_sha, guard_sha):
    require((source_sha, worker_sha, guard_sha) == (GUARDED_SHA, WORKER_SHA, GUARD_MANIFEST_SHA),
        'EXP runtime and cross-runtime retention are restricted to exact b97/c56/ed63 source/key inputs')


def compile_command(executable, libraries):
    command = ['rustc', '--edition=2024', '-C', 'opt-level=3', '-C', 'target-cpu=native',
        str(ROOT / 'benchmarks/real-transactions/tx0_entry_prefix.rs'),
        '-L', f"dependency={libraries['rcs'].parent}", '-o', str(executable)]
    for alias, target in ALIASES.items():
        command += ['--extern', f'{alias}={libraries[target]}']
    return command


def run_bounded(command, log, timeout, memory_bytes=24 << 30, started=None):
    """One attached process group; wait/reap on exit, timeout and interruption."""
    parent = os.getpid()
    def limits():
        resource.setrlimit(resource.RLIMIT_AS, (memory_bytes, memory_bytes))
        libc = ctypes.CDLL(None, use_errno=True)
        if libc.prctl(1, signal.SIGKILL, 0, 0, 0) != 0 or os.getppid() != parent:
            os._exit(125)
    child = None
    try:
        blocked = signal.pthread_sigmask(signal.SIG_BLOCK, {signal.SIGTERM, signal.SIGINT})
        try:
            def setup():
                limits()
                signal.pthread_sigmask(signal.SIG_SETMASK, blocked)
            child = subprocess.Popen(command, stdout=log, stderr=subprocess.STDOUT,
                env=dict(os.environ, RAYON_NUM_THREADS='4', OMP_NUM_THREADS='4'),
                start_new_session=True, preexec_fn=setup)
        finally:
            signal.pthread_sigmask(signal.SIG_SETMASK, blocked)
        if started:
            started(child.pid)
        deadline = time.monotonic() + timeout
        while True:
            pid, status, usage = os.wait4(child.pid, os.WNOHANG)
            if pid:
                child.returncode = os.waitstatus_to_exitcode(status)
                return child.returncode, usage.ru_maxrss
            if time.monotonic() >= deadline:
                raise TimeoutError(f'Attached child exceeded {timeout}s: {command[0]}')
            time.sleep(0.05)
    finally:
        if child is not None:
            previous = {sig: signal.signal(sig, signal.SIG_IGN)
                for sig in (signal.SIGTERM, signal.SIGINT)}
            try:
                for sig in (signal.SIGTERM, signal.SIGKILL):
                    try:
                        os.killpg(child.pid, sig)
                    except ProcessLookupError:
                        pass
                    if child.returncode is None:
                        try:
                            child.wait(timeout=5)
                        except subprocess.TimeoutExpired:
                            pass
                child.wait()
            finally:
                for sig, handler in previous.items():
                    signal.signal(sig, handler)


def main():
    signal.signal(signal.SIGTERM, interrupted)
    signal.signal(signal.SIGINT, interrupted)
    parser = argparse.ArgumentParser(description=__doc__)
    for name in ('runtime-manifest', 'source', 'bundle', 'facts', 'boundaries',
                 'host-trace', 'resources', 'input-manifest', 'output'):
        parser.add_argument('--' + name, required=True, type=Path)
    parser.add_argument('--trie-inputs', type=Path, required=True)
    parser.add_argument('--source-manifest', type=Path)
    parser.add_argument('--source-sha256')
    parser.add_argument('--source-manifest-sha256')
    parser.add_argument('--guard-manifest', type=Path)
    parser.add_argument('--guard-manifest-sha256')
    parser.add_argument('--appended-worker', type=Path)
    parser.add_argument('--appended-worker-sha256')
    parser.add_argument('--timeout-seconds', type=int, default=1800)
    parser.add_argument('--transaction-index', type=int, required=True)
    parser.add_argument('--initial-owner', type=int, required=True)
    parser.add_argument('--require-closed-message', action='store_true')
    args = parser.parse_args()
    output = args.output.resolve()
    assert not output.exists() and output != ROOT and ROOT not in output.parents
    require(1 <= args.timeout_seconds <= 3600, 'Bounded single-run deadline required')
    source_sha = checked_source(args)['sha256']
    require(bool(args.appended_worker) == bool(args.appended_worker_sha256),
        'Worker JSON and explicit reviewed SHA must be supplied together')
    worker = checked_worker(args.appended_worker, args.appended_worker_sha256) if args.appended_worker else None
    require_fixed_runtime_scope(source_sha, worker['sha256'] if worker else None,
        digest(args.guard_manifest) if args.guard_manifest else None)
    extracted = json.loads(args.input_manifest.read_bytes())
    assert 0 <= args.transaction_index < 30 and 0 < args.initial_owner < 2**32
    assert extracted['transaction_index'] == args.transaction_index
    assert extracted['output_sha256'] == digest(args.trie_inputs)
    runtime, libraries = checked_runtime(args.runtime_manifest)
    output.mkdir(parents=True)
    executable = output / 'indexed-message-prefix'
    driver = ROOT / 'benchmarks/real-transactions/tx0_entry_prefix.rs'
    helper = ROOT / 'benchmarks/real-transactions/tx0_root_prelude.rs'
    gatherer = ROOT / 'benchmarks/real-transactions/component_inputs.rs'
    hash_helper = ROOT / 'benchmarks/real-transactions/tx0_hash_fragment.rs'
    journal_helper = ROOT / 'benchmarks/real-transactions/tx0_journal_declarations.rs'
    copy_helper = ROOT / 'benchmarks/real-transactions/tx0_copy_fragment.rs'
    return_helper = ROOT / 'benchmarks/real-transactions/tx0_return_fragment.rs'
    exp_helper = ROOT / 'benchmarks/real-transactions/tx0_exp_power_two.rs'
    root_helper = ROOT / 'benchmarks/real-transactions/tx0_root_completion.rs'
    claim_helper = ROOT / 'benchmarks/real-transactions/tx0_message_claim.rs'
    command = ['rustc', '--edition=2024', '-C', 'opt-level=3', '-C', 'target-cpu=native',
               str(driver), '-L', f"dependency={libraries['rcs'].parent}", '-o', str(executable)]
    for alias, target in ALIASES.items():
        command += ['--extern', f'{alias}={libraries[target]}']
    inputs = [args.source, args.bundle, args.facts, args.boundaries, args.host_trace, args.resources]
    all_inputs = inputs + ([args.trie_inputs] if args.trie_inputs else [])
    generation = [str(executable), '--source-sha256', source_sha]
    if worker:
        generation += ['--appended-worker', worker['path'], worker['sha256']]
    generation += ['--indexed', str(args.transaction_index),
                  str(args.initial_owner), *map(str, inputs), str(output / 'fragment')]
    if args.trie_inputs:
        generation.append(str(args.trie_inputs))
    manifest = dict(scope=__doc__, compiled_source=runtime['compiled_source_commit'],
        driver_source_commit=subprocess.check_output(['git', 'rev-parse', 'HEAD'], cwd=ROOT, text=True).strip(),
        runtime_manifest_sha256=digest(args.runtime_manifest),
        runtime_policy=runtime_identity(digest(args.runtime_manifest)),
        source_files={str(path.relative_to(ROOT)): digest(path) for path in (driver, helper, gatherer, hash_helper, journal_helper, copy_helper, return_helper, exp_helper, root_helper, claim_helper, Path(__file__),
                      ROOT / 'benchmarks/real-transactions/tx29_message_run.py',
                      ROOT / 'benchmarks/real-transactions/message_root_prelude.rs',
                      ROOT / 'benchmarks/real-transactions/message_claim.rs',
                      ROOT / 'benchmarks/real-transactions/message_empty_transfer.rs',
                      ROOT / 'benchmarks/real-transactions/message_native_fragment.rs',
                      ROOT / 'benchmarks/real-transactions/message_exp_fragment.rs',
                      ROOT / 'benchmarks/real-transactions/message_empty_root.rs',
                      ROOT / 'benchmarks/real-transactions/tx29_message_plan.rs')},
        inputs=[dict(path=str(path.resolve()), sha256=digest(path)) for path in all_inputs],
        checked_trie_inputs=bool(args.trie_inputs), transaction_index=args.transaction_index,
        initial_owner=args.initial_owner, input_manifest_sha256=digest(args.input_manifest),
        source_sha256=source_sha,
        source_export_manifest_sha256=digest(args.source_manifest) if args.source_manifest else None,
        guard_manifest_sha256=digest(args.guard_manifest) if args.guard_manifest else None,
        appended_worker=worker, expected_components=898 if worker else 897,
        fixed_key_acceptance_claimed=False,
        require_closed_message=args.require_closed_message,
        libraries=runtime['libraries'], compile_command=command,
        workers=dict(native=4, rayon=4), address_space_cap_bytes=24 << 30,
        driver_only_compilation=True, no_proof=True, runs=[])
    phases = [('compile_driver', command), ('generate_actual_entry', generation)]
    try:
        for phase, cmd in phases:
            with (output / f'{phase}.log').open('w') as log:
                status, rss = run_bounded(cmd, log, args.timeout_seconds)
            manifest['runs'].append(dict(phase=phase, returncode=status, peak_rss_kib=rss))
            if executable.exists():
                manifest['executable_sha256'] = digest(executable)
            (output / 'manifest.json').write_text(json.dumps(manifest, indent=2) + '\n')
            if status:
                raise RuntimeError((output / f'{phase}.log').read_text())
    except BaseException as error:
        manifest.update(completed=False, failure=repr(error), all_children_reaped=True)
        (output / 'manifest.json').write_text(json.dumps(manifest, indent=2) + '\n')
        raise
    manifest['outputs_sha256'] = {str(path.relative_to(output)): digest(path)
                                  for path in (output / 'fragment').iterdir()}
    report = json.loads((output / 'fragment/report.json').read_bytes())
    manifest['closed_message'] = report['closed_message'] is True
    if args.require_closed_message and not manifest['closed_message']:
        manifest['completed'] = False
        manifest['failure'] = 'Actual execution did not close the typed message witness'
        (output / 'manifest.json').write_text(json.dumps(manifest, indent=2) + '\n')
        raise RuntimeError(manifest['failure'])
    manifest['completed'] = True
    manifest['all_children_reaped'] = True
    (output / 'manifest.json').write_text(json.dumps(manifest, indent=2) + '\n')
    print(json.dumps(dict(completed=True, output=str(output),
                         closed_message=manifest['closed_message'], no_proof=True)))


if __name__ == '__main__':
    main()
