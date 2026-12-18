#!/usr/bin/env python3
"""Conditional nominal 64-lane capacity bound; no RCS trace or runtime forecast."""
import argparse
import csv
from fractions import Fraction
import hashlib
import json
from pathlib import Path
import subprocess


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('--output', type=Path, required=True)
    args = parser.parse_args()
    root = Path(__file__).resolve().parents[2]
    paths = [root / 'benchmarks/word-chiplets/results/2026-12-18-original-evm-once/geometry.json',
             root / 'benchmarks/real-transactions/rsp-host-replay-v1/opcodes.csv']
    raw = [path.read_bytes() for path in paths]
    geometry = json.loads(raw[0])
    opcodes = list(csv.DictReader(raw[1].decode().splitlines()))
    components = geometry['components']
    selected = [item for item in components if item['name'].startswith('opcode_family_PUSH1_0x60_to_PUSH32_0x7F_')]
    assert len(components) == 897 and len(selected) == 3
    assert {item['name'].rsplit('_', 1)[-1] for item in selected} == {'pessimistic', '1', '2'}
    total_rows = sum(item['defined_boolean_rows'] for item in components)
    assert total_rows == geometry['boolean_support_span_rows'] == 931121
    minimum_rows = min(item['defined_boolean_rows'] for item in selected)
    attempts = sum(int(item['visits']) for item in opcodes if 0x60 <= int(item['opcode'], 16) <= 0x7f)
    assert minimum_rows == 2438 and attempts == 66864
    live_rows_lower_bound = minimum_rows * attempts
    padding_lanes_upper_bound = 63 * total_rows
    ratio = 1 + Fraction(padding_lanes_upper_bound, live_rows_lower_bound)
    result = dict(schema_version=1,
        source_commit=subprocess.check_output(['git', 'rev-parse', 'HEAD'], cwd=root, text=True).strip(),
        inputs=[dict(path=str(path.relative_to(root)), sha256=hashlib.sha256(data).hexdigest()) for path, data in zip(paths, raw)],
        fixed_catalogue_components=len(components), fixed_catalogue_row_sum=total_rows,
        push_workers=[dict(id=item['id'], name=item['name'], rows=item['defined_boolean_rows']) for item in selected],
        attempted_push1_through_push32=attempts, excluded_push0=True,
        live_scalar_rows_lower_bound=live_rows_lower_bound, unused_pack_lanes_upper_bound=padding_lanes_upper_bound,
        nominal_capacity_ratio_upper_bound=float(ratio), ratio_numerator=ratio.numerator, ratio_denominator=ratio.denominator,
        added_static_rows_ratio_coefficient=float(Fraction(63, live_rows_lower_bound)),
        formulas=['L = sum_i G_i*n_i; P = sum_i G_i*ceil(n_i/64)',
            '64*P - L <= 63*sum_active G_i <= 63*931121',
            'L >= 2438*66864 = 163014432',
            'P/(L/64) <= 1 + 63*931121/163014432',
            'With delta_G added static rows, replace 931121 by 931121+delta_G'],
        assumptions=['One aggregated proof across the real block; separate per-transaction proofs reset rounding',
            'Genuine execution-to-original-worker matching: each attempted PUSH1-PUSH32 uses one of the three pooled PUSH workers',
            'Fixed original 897-source catalogue; extra public-boundary/fork/native rows must be added explicitly'],
        limitations=['Conditional nominal capacity inequality, not actual RCS conformation/helper visit counts',
            'Does not bound data-dependent retained-row overhead, sumcheck allocation or IOP time',
            'The aggregate proof builder and real execution-to-witness generator are not implemented by this analysis'])
    output = args.output.resolve()
    assert not output.exists() and root != output and root not in output.parents
    output.parent.mkdir(parents=True, exist_ok=True)
    output.write_text(json.dumps(result, indent=2) + '\n')
    print(json.dumps(result))


if __name__ == '__main__':
    main()
