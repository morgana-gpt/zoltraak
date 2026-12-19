#!/usr/bin/env python3
"""Canonical post-merge header identity, without fork/block validation.

An explicit schema is required: Shanghai has 17 fields, Cancun 20, and
Prague/Osaka 21. Matching a hash does not authenticate fork activation, the
parent, transaction/state/receipt/request contents, system calls or consensus.
The unchanged local RLP/Keccak helpers are byte-pinned before use.
"""
import argparse
import hashlib
import importlib.util
import json
from pathlib import Path
import re
import sys


MAX_JSON_BYTES = 64 << 20
MAX_RLP_BYTES = 4096
SPEC_COMMIT = '10b6ce9c664e44099bca63387faf88504fa68e1f'
EIPS_COMMIT = '608e014ca95fcacb09075b02dae508c21a4836e3'
# Field order: execution-specs/<SPEC_COMMIT>/src/ethereum/forks/{fork}/blocks.py.
# Cancun's three-field tail: EIP-4844 + EIP-4788; requestsHash: EIP-7685.
SHANGHAI = ('parentHash', 'sha3Uncles', 'miner', 'stateRoot', 'transactionsRoot',
    'receiptsRoot', 'logsBloom', 'difficulty', 'number', 'gasLimit', 'gasUsed',
    'timestamp', 'extraData', 'mixHash', 'nonce', 'baseFeePerGas', 'withdrawalsRoot')
CANCUN = SHANGHAI + ('blobGasUsed', 'excessBlobGas', 'parentBeaconBlockRoot')
PRAGUE = CANCUN + ('requestsHash',)
SCHEMAS = dict(shanghai=SHANGHAI, cancun=CANCUN, prague=PRAGUE, osaka=PRAGUE)
WIDTHS = dict(parentHash=32, sha3Uncles=32, miner=20, stateRoot=32,
    transactionsRoot=32, receiptsRoot=32, logsBloom=256, mixHash=32, nonce=8,
    withdrawalsRoot=32, parentBeaconBlockRoot=32, requestsHash=32)
# These quantities have an explicit bounded encoding domain. Blob counters are
# uint64 (EIP-4844); other scalars are bounded to 256 bits, not truncated to u64.
INTEGER_BITS = dict(difficulty=256, number=256, gasLimit=256, gasUsed=256,
    timestamp=256, baseFeePerGas=256, blobGasUsed=64, excessBlobGas=64)
# RPC body/metadata fields are deliberately excluded from header encoding and
# reported as unchecked. Every other extra key, including future header tails,
# is rejected even if its value is null or zero.
RPC_METADATA = frozenset(('hash', 'size', 'totalDifficulty', 'transactions',
    'uncles', 'withdrawals'))
HELPER_SHA256 = {
    'eth_encoding.py': '4063f0b818d6bb61ff6f491e45ddc55c5f51a9cb281d5b25e8c89196d3760166',
    'audit_block_input.py': '0646d210cc9a1b217117bb4da6d3cb7972d7456168fa75ebdae8352674410ffd',
    '../word-chiplets/sha3-replay/make-fixtures.py': '3fa91198adf39e2711447c9638ae0e761da32b4144b5d8abbac9b32aa646e00c',
}


def require(condition, reason):
    if not condition:
        raise ValueError(reason)


def unique_object(pairs):
    result = {}
    for name, value in pairs:
        require(name not in result, f'duplicate JSON key: {name}')
        result[name] = value
    return result


def quantity(value, bits, name):
    if type(value) is int:
        number = value
    else:
        require(isinstance(value, str) and
            re.fullmatch(r'0x(?:0|[1-9a-f][0-9a-f]*)', value),
            f'{name}: canonical lowercase integer quantity required')
        require(len(value) <= 2 + (bits + 3) // 4, f'{name}: integer width')
        number = int(value[2:], 16)
    require(0 <= number < 1 << bits, f'{name}: integer width')
    return number


def data_bytes(value, length, name):
    require(isinstance(value, str) and
        re.fullmatch(r'0x(?:[0-9a-f]{2})*', value),
        f'{name}: lowercase whole-byte hex required')
    if length is None:
        require(len(value) <= 66, f'{name}: at most 32 bytes')
    else:
        require(len(value) == 2 + 2 * length, f'{name}: expected {length} bytes')
    return bytes.fromhex(value[2:])


def helpers():
    """Load only the exact published local helpers; no external dependency."""
    directory = Path(__file__).resolve().parent
    for name, expected in HELPER_SHA256.items():
        require(hashlib.sha256((directory / name).read_bytes()).hexdigest() == expected,
            f'unchanged helper source required: {name}')
    # audit_block_input imports eth_encoding by name. The same exact local module
    # must serve that import even when this API is loaded from another directory.
    modules = []
    for name in ('eth_encoding', 'audit_block_input'):
        path = directory / (name + '.py')
        previous = sys.modules.get(name)
        if previous is not None:
            require(Path(getattr(previous, '__file__', '')).resolve() == path,
                f'conflicting helper module: {name}')
            module = previous
        else:
            spec = importlib.util.spec_from_file_location(name, path)
            module = importlib.util.module_from_spec(spec)
            sys.modules[name] = module
            try:
                spec.loader.exec_module(module)
            except BaseException:
                sys.modules.pop(name, None)
                raise
        modules.append(module)
    return tuple(modules)


def encode_header(header, fork):
    """Return canonical RLP for one explicitly selected supported header schema.

    No fork is inferred from height, timestamp or optional fields. Missing/null
    tail fields, fields from another fork and unknown future fields all reject.
    RPC metadata/body contents are not authenticated by this function.
    """
    require(isinstance(header, dict) and fork in SCHEMAS, 'explicit supported header schema required')
    fields = SCHEMAS[fork]
    missing = set(fields) - set(header)
    extra = set(header) - set(fields) - RPC_METADATA
    require(not missing, f'missing required header fields: {sorted(missing)}')
    require(not extra, f'unsupported header/RPC fields: {sorted(extra)}')
    values = []
    for name in fields:
        if name in WIDTHS or name == 'extraData':
            values.append(data_bytes(header[name], WIDTHS.get(name), name))
        else:
            number = quantity(header[name], INTEGER_BITS[name], name)
            values.append(number.to_bytes((number.bit_length() + 7) // 8, 'big'))
    encoding, audit = helpers()
    require(values[1] == encoding.keccak(encoding.rlp([]))
        and values[7] == b'' and values[14] == bytes(8),
        'post-merge ommers/difficulty/nonce constants required')
    encoded = encoding.rlp(values)
    require(len(encoded) <= MAX_RLP_BYTES and audit.decode_rlp(encoded) == values,
        'canonical bounded header RLP required')
    return encoded


def header_identity(header, fork, expected_hash):
    expected = data_bytes(expected_hash, 32, 'reviewed expected header hash')
    encoded = encode_header(header, fork)
    encoding, _ = helpers()
    actual = encoding.keccak(encoded)
    require(actual == expected, 'canonical header hash differs from reviewed hash')
    if 'hash' in header:
        require(data_bytes(header['hash'], 32, 'RPC header hash') == expected,
            'RPC header hash label differs')
    return dict(schema_version=1, scope=__doc__, header_schema=fork,
        header_fields=list(SCHEMAS[fork]), field_count=len(SCHEMAS[fork]),
        block_number=quantity(header['number'], 256, 'number'),
        block_hash='0x' + actual.hex(), parent_hash=header['parentHash'],
        canonical_rlp='0x' + encoded.hex(), canonical_rlp_bytes=len(encoded),
        canonical_rlp_sha256=hashlib.sha256(encoded).hexdigest(), header_hash_verified=True,
        unchecked_rpc_fields=sorted(set(header) & RPC_METADATA - {'hash'}),
        execution_specs_commit=SPEC_COMMIT, eips_commit=EIPS_COMMIT,
        helper_sha256=dict(HELPER_SHA256), semantic_validation_performed=False,
        fork_activation_verified=False, source_fork_compatibility_verified=False,
        consensus_verified=False, full_block_accepted=False)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('--input', type=Path, required=True)
    parser.add_argument('--input-sha256', required=True)
    parser.add_argument('--header-member', choices=('root', 'result', 'block', 'parent_header'), required=True)
    parser.add_argument('--fork', choices=tuple(SCHEMAS), required=True)
    parser.add_argument('--expected-hash', required=True)
    parser.add_argument('--output', type=Path, required=True)
    args = parser.parse_args()
    require(re.fullmatch(r'[0-9a-f]{64}', args.input_sha256), 'exact input SHA256 required')
    source = args.input.resolve()
    require(source.is_file() and source.stat().st_size <= MAX_JSON_BYTES, 'bounded input JSON required')
    with source.open('rb') as stream:
        raw = stream.read(MAX_JSON_BYTES + 1)
    require(len(raw) <= MAX_JSON_BYTES and hashlib.sha256(raw).hexdigest() == args.input_sha256,
        'input differs from reviewed exact bytes')
    document = json.loads(raw, object_pairs_hook=unique_object)
    require(isinstance(document, dict), 'header input object required')
    if args.header_member == 'result':
        require(document.get('jsonrpc') == '2.0' and 'error' not in document,
            'successful JSON-RPC response required')
    header = document if args.header_member == 'root' else document[args.header_member]
    report = header_identity(header, args.fork, args.expected_hash)
    report.update(input=dict(path=str(source), sha256=args.input_sha256, bytes=len(raw),
        header_member=args.header_member),
        identity_module_sha256=hashlib.sha256(Path(__file__).read_bytes()).hexdigest())
    output = args.output.resolve()
    project = Path(__file__).resolve().parents[2]
    require(not output.exists() and output != project and project not in output.parents,
        'fresh external report output required')
    with output.open('x', encoding='utf-8') as stream:
        json.dump(report, stream, sort_keys=True, indent=2)
        stream.write('\n')
    print(json.dumps(dict(output=str(output), header_schema=args.fork,
        block_number=report['block_number'], block_hash=report['block_hash'],
        field_count=report['field_count'], header_hash_verified=True, full_block_accepted=False)))


if __name__ == '__main__':
    main()
