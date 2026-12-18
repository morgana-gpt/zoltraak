#!/usr/bin/env python3
"""Export physical frames from the already checked canonical header fixture.

Only a file write is inserted into the exact retained proof driver. Both modes
run generation/admission/balance checks in smoke mode; the separate full gate
already checked their proofs. This makes physical frame equality explicit.
"""
import argparse
import hashlib
import json
import os
from pathlib import Path
import resource
import shutil
import signal
import subprocess


def sha(path):
    return hashlib.sha256(Path(path).read_bytes()).hexdigest()


def cap():
    resource.setrlimit(resource.RLIMIT_AS, (24 << 30, 24 << 30))


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument('--gate', type=Path, required=True)
    parser.add_argument('--output', type=Path, required=True)
    args = parser.parse_args()
    gate = args.gate.resolve()
    output = args.output.resolve()
    output.mkdir(parents=True, exist_ok=False)
    reference = json.loads((gate / 'validation.json').read_text())
    environment = dict(os.environ, RAYON_NUM_THREADS='4')
    commands = []

    def run(command, label):
        with (output / f'{label}.log').open('w') as log:
            process = subprocess.Popen(command, env=environment, stdout=log,
                                       stderr=subprocess.STDOUT, preexec_fn=cap)
            record = {'command': list(map(str, command)), 'pid': process.pid, 'label': label}
            print(json.dumps(record), flush=True)
            try:
                code = process.wait()
            except BaseException:
                process.terminate()
                try:
                    process.wait(timeout=10)
                except subprocess.TimeoutExpired:
                    process.kill()
                    process.wait()
                raise
            record.update(exit_code=code, reaped=True)
            commands.append(record)
            assert code == 0, record

    records = {}
    needle = 'std::fs::write(output.join("rows.json"),serde_json::to_vec_pretty(&batch.rows)?)?;'
    inserted = 'std::fs::write(output.join("frames.json"),serde_json::to_vec(&batch.frames)?)?;\n'
    for mode, commit in [('t2', '99ec1fc18c860e350a992952f55d17d413d8bca1'),
                         ('repeated', '6e76228a60c9d9e8301d9d367de0d2d4b3a33788')]:
        directory = output / f'{mode}-driver'
        directory.mkdir()
        for name in ['replay.rs', 'counted-replay.rs', 'access-trace.rs']:
            shutil.copy2(gate / f'{mode}-driver' / name, directory / name)
        source = gate / f'{mode}-driver/access-replay.rs'
        assert sha(source) == reference['modes'][mode]['driver_sha256']
        text = source.read_text()
        assert text.count(needle) == 1
        (directory / 'access-replay.rs').write_text(text.replace(needle, inserted + needle))
        manifest_path = Path(reference['runtime_records'][commit]['manifest'])
        assert sha(manifest_path) == reference['runtime_records'][commit]['sha256']
        manifest = json.loads(manifest_path.read_text())
        selected = {}
        for library in manifest['libraries']:
            assert sha(library['frozen']) == library['sha256']
            if library['target'] in ['rcs', 'serde_json', 'experimental_parallel']:
                assert library['target'] not in selected
                selected[library['target']] = library['frozen']
        executable = directory / 'replay'
        command = ['rustc', '--edition=2024', '-O', str(directory / 'access-replay.rs'),
                   '-o', str(executable), '-L', f'dependency={Path(selected["rcs"]).parent}']
        for alias, target in [('rcs', 'rcs'), ('serde_json', 'serde_json'), ('parallel', 'experimental_parallel')]:
            command += ['--extern', f'{alias}={selected[target]}']
        run(command, f'{mode}-compile')
        result = output / mode
        # Reuse the exact fee fixture already passed to that mode's full proof.
        proof_command = next(item['command'] for item in reference['commands']
                             if item['label'] == f'{mode}-proof')
        run([str(executable), proof_command[1], proof_command[2], proof_command[3],
             proof_command[4], str(result), 'smoke'], f'{mode}-generate')
        for name in ['rows.json', 'boundary.json']:
            assert (result / name).read_bytes() == (gate / mode / name).read_bytes()
        frames = json.loads((result / 'frames.json').read_text())
        layouts = json.loads((gate / 'catalogue_layouts.json').read_text())['layouts']
        assert len(frames) == len(layouts) == 415
        assert all(len(row) == layout['primary_words'] for rows, layout in zip(frames, layouts) for row in rows)
        records[mode] = {'frames_sha256': sha(result / 'frames.json'), 'frame_count': sum(map(len, frames)),
                         'primary_words': sum(len(row) for rows in frames for row in rows),
                         'original_driver_sha256': sha(source), 'export_driver_sha256': sha(directory / 'access-replay.rs'),
                         'rows_and_boundary_match_full_proof_fixture': True}
    assert (output / 't2/frames.json').read_bytes() == (output / 'repeated/frames.json').read_bytes()
    result = {'reference_full_gate_sha256': sha(gate / 'validation.json'), 'modes': records,
              'physical_frames_byte_identical': True, 'source_record_count': 415,
              'scope': 'physical frame export only; proof logic unchanged; full proofs belong to the referenced separate gate',
              'commands': commands, 'controller_sha256': sha(__file__)}
    (output / 'validation.json').write_text(json.dumps(result, indent=2) + '\n')


if __name__ == '__main__':
    def interrupted(signum, frame):
        raise KeyboardInterrupt(f'signal {signum}')
    signal.signal(signal.SIGTERM, interrupted)
    main()
