#!/usr/bin/env python3
"""Independent integer reference for the parsed-header arithmetic contract."""
import json
import sys
from pathlib import Path

MAX256 = (1 << 256) - 1
CAP = 1 << 24


def case(name, **changes):
    values = dict(nonce=0, gas_limit=21_000, block_available_gas=CAP,
                  data_zero_bytes=0, data_nonzero_bytes=0, access_addresses=0,
                  access_storage_keys=0, authorization_count=0, is_creation=0,
                  fee_cap=100, priority_cap=3, base_fee=7)
    values.update(changes)
    v = values
    tokens = v['data_zero_bytes'] + 4 * v['data_nonzero_bytes']
    length = v['data_zero_bytes'] + v['data_nonzero_bytes']
    intrinsic = (21_000 + 4 * tokens + 2_400 * v['access_addresses']
                 + 1_900 * v['access_storage_keys'] + 25_000 * v['authorization_count']
                 + v['is_creation'] * (32_000 + 2 * ((length + 31) // 32)))
    floor = 21_000 + 10 * tokens
    valid = (v['nonce'] < (1 << 64) - 1 and v['is_creation'] in (0, 1)
             and all(v[key] < CAP for key in ['data_zero_bytes', 'data_nonzero_bytes',
                     'access_addresses', 'access_storage_keys', 'authorization_count'])
             and 0 <= v['priority_cap'] <= v['fee_cap'] <= MAX256
             and v['base_fee'] <= v['fee_cap']
             and v['gas_limit'] <= min(CAP, v['block_available_gas'])
             and v['gas_limit'] >= max(intrinsic, floor)
             and (not v['is_creation'] or length <= 49_152))
    price = v['base_fee'] + min(v['priority_cap'], v['fee_cap'] - v['base_fee'])
    result = ([v['nonce'] + 1, v['gas_limit'] - intrinsic, intrinsic, floor, length]
              + [(price >> (64 * i)) & ((1 << 64) - 1) for i in range(4)]) if valid else None
    inputs = {key: value for key, value in v.items() if key not in ['fee_cap', 'priority_cap', 'base_fee']}
    for prefix in ['fee_cap', 'priority_cap', 'base_fee']:
        inputs.update({f'{prefix}_{i}': (v[prefix] >> (64 * i)) & ((1 << 64) - 1) for i in range(4)})
    return dict(name=name, inputs=inputs, accepted=valid, expected_results=result)


cases = [
    case('minimum'),
    case('zero_price', fee_cap=0, priority_cap=0, base_fee=0),
    case('legacy_normalized', fee_cap=17, priority_cap=17, base_fee=10),
    case('priority_capped', fee_cap=10, priority_cap=10, base_fee=9),
    case('tip_tie', fee_cap=12, priority_cap=5, base_fee=7),
    case('no_headroom', fee_cap=100, priority_cap=100, base_fee=100),
    case('maximum_price', fee_cap=MAX256, priority_cap=MAX256, base_fee=MAX256),
    case('maximum_price_after_tip', fee_cap=MAX256, priority_cap=MAX256, base_fee=1),
    case('high_limb_fee', fee_cap=1 << 200, priority_cap=1 << 199, base_fee=(1 << 199) + 5),
    case('inclusive_gas_cap_and_nonce_successor', gas_limit=CAP, nonce=(1 << 64) - 2),
    case('binding_floor', gas_limit=21_160, data_nonzero_bytes=4),
    case('mixed_calldata', gas_limit=21_290, data_zero_bytes=1, data_nonzero_bytes=7),
    case('creation_exact_size', gas_limit=512_520, is_creation=1, data_zero_bytes=49_152),
    case('ordinary_data_above_initcode_cap', gas_limit=512_530, data_zero_bytes=49_153),
    case('lists_include_duplicates', gas_limit=100_000, access_addresses=2, access_storage_keys=3, authorization_count=2),
    case('large_authorization_count', gas_limit=16_771_000, authorization_count=670),
    case('reject_gas_cap_plus_one', gas_limit=CAP + 1),
    case('reject_block_budget', block_available_gas=20_999),
    case('reject_exhausted_nonce', nonce=(1 << 64) - 1),
    case('reject_intrinsic', gas_limit=20_999),
    case('reject_floor_despite_intrinsic_coverage', gas_limit=21_116, data_nonzero_bytes=4),
    case('reject_floor_minus_one', gas_limit=21_159, data_nonzero_bytes=4),
    case('reject_initcode_plus_one', gas_limit=1_000_000, is_creation=1, data_zero_bytes=49_153),
    case('reject_priority_cap', fee_cap=99, priority_cap=100),
    case('reject_base_fee', fee_cap=6, priority_cap=0),
    case('reject_high_limb_priority', fee_cap=MAX256 - 1, priority_cap=MAX256, base_fee=0),
    case('reject_noncanonical_creation', is_creation=2, gas_limit=100_000),
    case('reject_large_counts', data_zero_bytes=1 << 63, gas_limit=CAP),
    case('reject_high_gas_bits', gas_limit=(1 << 63) + 21_000),
    case('reject_authorization_charge_over_cap', authorization_count=671, gas_limit=CAP),
]
Path(sys.argv[1]).write_text(json.dumps(cases, indent=2) + '\n')
