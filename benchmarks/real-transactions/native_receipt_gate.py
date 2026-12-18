#!/usr/bin/env python3
"""Bounded outer-recovery gate on actual bytes and an equivalent high-s signature."""
import argparse
import copy
import json
from pathlib import Path
import signal
import subprocess

from tx29_message_run import ROOT, digest, interrupted, run

ORDER = 0xfffffffffffffffffffffffffffffffebaaedce6af48a03bbfd25e8cd0364141


def main():
    signal.signal(signal.SIGTERM, interrupted)
    signal.signal(signal.SIGINT, interrupted)
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('--target-dir', required=True, type=Path)
    parser.add_argument('--output', required=True, type=Path)
    args = parser.parse_args()
    output = args.output.resolve()
    assert not output.exists() and output != ROOT and ROOT not in output.parents
    output.mkdir(parents=True)
    source = ROOT / 'tools/rsp-offline-replay/src/bin/check_native_receipts.rs'
    original = ROOT / 'benchmarks/real-transactions/rsp-host-deltas-v1/native-receipts.json'
    rows = json.loads(original.read_bytes())
    assert len(rows) == 2
    binary = args.target_dir / 'release/check_native_receipts'
    command = ['cargo', 'build', '--release', '--locked', '--offline', '--jobs', '4',
        '--manifest-path', str(ROOT / 'tools/rsp-offline-replay/Cargo.toml'),
        '--target-dir', str(args.target_dir), '--bin', 'check_native_receipts']
    report = dict(scope=__doc__, source_commit=subprocess.check_output(['git', 'rev-parse', 'HEAD'], cwd=ROOT, text=True).strip(),
        checker_sha256=digest(source), input_sha256=digest(original), build_command=command,
        workers=dict(native=4, rayon=4), address_space_cap_bytes=24 << 30, cases=[])
    with (output / 'build.log').open('w') as log:
        status, rss = run(command, log)
    report['build'] = dict(returncode=status, peak_rss_kib=rss)
    (output / 'manifest.json').write_text(json.dumps(report, indent=2) + '\n')
    if status:
        raise RuntimeError((output / 'build.log').read_text())
    report['binary_sha256'] = digest(binary)
    cases = [('actual-two-host-receipts', rows, True)]
    twin = copy.deepcopy(rows[:1])
    value = bytearray.fromhex(twin[0]['input'][2:])
    value[63] = 55 - value[63]
    value[96:128] = (ORDER - int.from_bytes(value[96:128], 'big')).to_bytes(32, 'big')
    twin[0]['input'] = '0x' + value.hex()
    cases.append(('equivalent-symmetric-signature', twin, True))
    for name, offset in [('nonzero-v-padding', 32), ('zero-r', 64)]:
        altered = copy.deepcopy(rows[:1]); value = bytearray.fromhex(altered[0]['input'][2:])
        if offset == 32:
            value[offset] = 1
        else:
            value[offset:offset + 32] = bytes(32)
        altered[0]['input'] = '0x' + value.hex(); cases.append((name, altered, False))
    altered = copy.deepcopy(rows[:1]); altered[0]['gas_remaining'] += 1
    cases.append(('changed-gas', altered, False))
    altered = copy.deepcopy(rows[:1]); altered[0]['output'] = '0x' + '00' * 32
    # Match the altered output's hash so only recovery/output equality can reject.
    import sys
    sys.path.insert(0, str(ROOT / 'benchmarks/real-transactions'))
    from eth_encoding import keccak
    altered[0]['output_keccak'] = '0x' + keccak(bytes(32)).hex()
    cases.append(('changed-recovery-output-with-matching-hash', altered, False))
    for name, values, expected in cases:
        path = output / (name + '.json')
        path.write_text(json.dumps(values, indent=2) + '\n')
        cmd = [str(binary), '--host-input', str(path), '--expected-count', str(len(values))]
        with (output / (name + '.log')).open('w') as log:
            status, rss = run(cmd, log)
        report['cases'].append(dict(name=name, expected_acceptance=expected, returncode=status,
            expected_result=(status == 0) == expected, peak_rss_kib=rss, input_sha256=digest(path)))
        (output / 'manifest.json').write_text(json.dumps(report, indent=2) + '\n')
        if (status == 0) != expected:
            raise RuntimeError((output / (name + '.log')).read_text())
    report['completed'] = True
    report['scope_limit'] = 'host byte checks only; no run/child/clock binding or message/block proof is inferred'
    (output / 'manifest.json').write_text(json.dumps(report, indent=2) + '\n')
    print(json.dumps(dict(completed=True, cases=len(cases), actual_receipts=2, output=str(output))))


if __name__ == '__main__':
    main()
