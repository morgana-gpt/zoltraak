"""Bounded public-byte completion for already proof-verified message claims.

Pure helpers; these do not verify an IOP, signature, fork or native recovery.
The outer controller supplies claims only after its actual pinned verifier.
"""

MAX_LOGS = 4096
MAX_DATA_BYTES = 1 << 20
MAX_TOTAL_DATA_BYTES = 16 << 20
MAX_NATIVE_RECEIPTS = 1024


def require(condition, reason):
    if not condition:
        raise ValueError(reason)


def uint(value, bits, label):
    require(type(value) is int and 0 <= value < 2**bits, f'{label}: unsigned integer width')
    return value


def fixed_limbs(words, size):
    require(isinstance(words, list) and len(words) == (size+7)//8, 'fixed limb-array width')
    value = sum(uint(word, 64, 'limb') << (64*i) for i, word in enumerate(words))
    require(value < 2**(8*size), 'nonzero padding beyond byte width')
    return value.to_bytes(size, 'big')


def bytes_hex(text, encoding, size=None, maximum=MAX_DATA_BYTES):
    require(isinstance(text, str) and text.startswith('0x') and len(text) % 2 == 0
        and len(text) <= 2+2*maximum, 'bounded prefixed byte string')
    value = encoding.hex_bytes(text)
    require(size is None or len(value) == size, 'fixed byte-string width')
    return value


def bloom(logs, encoding):
    value = 0
    for address, topics, _data in logs:
        for item in [address, *topics]:
            digest = encoding.keccak(item)
            for offset in (0, 2, 4):
                value |= 1 << (int.from_bytes(digest[offset:offset+2], 'big') & 2047)
    return value.to_bytes(256, 'big')


def receipt_commitments(bundle, transactions, claims, forward, preimages, encoding, audit):
    require(isinstance(preimages, dict) and set(preimages) == {'schema_version', 'transactions'}
        and type(preimages['schema_version']) is int and preimages['schema_version'] == 1, 'log-preimage schema')
    candidates = preimages['transactions']
    require(isinstance(candidates, list) and len(candidates) == len(claims)
        == len(forward['transactions']) and 1 <= len(claims) <= 30, 'exact byte-preimage coverage')
    cumulative, block_bloom, total_bytes, total_logs = 0, 0, 0, 0
    receipts, records = [], []
    for index, (claim, candidate, gas_row) in enumerate(zip(claims, candidates, forward['transactions'])):
        require(isinstance(candidate, dict) and set(candidate) == {'index', 'transaction_hash', 'logs', 'output'},
            'transaction-byte preimage fields')
        require(uint(candidate['index'], 32, 'transaction index') == index == gas_row['index']
            and candidate['transaction_hash'] == transactions[index]['hash'] == gas_row['transaction_hash'],
            'ordered transaction byte binding')
        public = claim['expected']
        summary, events = public['summary'], public['events']
        status = uint(summary['status'], 64, 'message status')
        require(status <= 2 and isinstance(events, list) and isinstance(candidate['logs'], list)
            and len(events) == len(candidate['logs']) == uint(summary['log_count'], 32, 'public log count'),
            'public/candidate ordered log count')
        require(status == 0 or not events, 'failed message may not publish committed logs')
        total_logs += len(events)
        require(total_logs <= MAX_LOGS, 'log-count bound')
        output = bytes_hex(candidate['output'], encoding)
        total_bytes += len(output)
        require(len(output) == uint(summary['output_size'], 64, 'output size')
            and encoding.keccak(output) == fixed_limbs(summary['output_hash'], 32), 'root output preimage mismatch')
        logs = []
        for ordinal, (event, supplied) in enumerate(zip(events, candidate['logs'])):
            require(isinstance(supplied, dict) and set(supplied) == {'index', 'address', 'topics', 'data'}, 'log preimage fields')
            require(uint(supplied['index'], 32, 'supplied log index') == ordinal
                == uint(event['index'], 32, 'public log index'), 'ordered public log index')
            address = fixed_limbs(event['address'], 20)
            require(bytes_hex(supplied['address'], encoding, 20) == address, 'log address mismatch')
            count = uint(event['topic_count'], 64, 'topic count')
            require(count <= 4 and isinstance(event['topics'], list) and len(event['topics']) == 4
                and isinstance(supplied['topics'], list) and len(supplied['topics']) == count, 'log topic dimensions')
            topics = [fixed_limbs(topic, 32) for topic in event['topics']]
            require(all(value == bytes(32) for value in topics[count:]), 'unused public topic padding')
            require([bytes_hex(topic, encoding, 32) for topic in supplied['topics']] == topics[:count], 'log topic mismatch')
            data = bytes_hex(supplied['data'], encoding)
            total_bytes += len(data)
            require(total_bytes <= MAX_TOTAL_DATA_BYTES, 'public byte-preimage budget')
            require(len(data) == uint(event['data_length'], 64, 'log data size')
                and encoding.keccak(data) == fixed_limbs(event['data_hash'], 32), 'log data preimage mismatch')
            logs.append([address, topics[:count], data])
        require(total_bytes <= MAX_TOTAL_DATA_BYTES, 'public byte-preimage budget')
        cumulative += uint(gas_row['charged_gas'], 32, 'charged gas')
        require(cumulative == uint(gas_row['cumulative_charged_gas'], 64, 'cumulative gas'), 'receipt gas accumulation')
        receipt_bloom = bloom(logs, encoding)
        block_bloom |= int.from_bytes(receipt_bloom, 'big')
        # Consensus binary form, not RLP-wrapping the typed envelope a second time.
        payload = encoding.rlp([int(status == 0), cumulative, receipt_bloom, logs])
        kind = uint(transactions[index]['type'], 8, 'signed transaction type')
        require(kind in (0, 1, 2), 'bounded historical receipt type')
        encoded = payload if kind == 0 else bytes([kind])+payload
        receipts.append(encoded)
        records.append(dict(index=index, transaction_hash=transactions[index]['hash'], type=kind,
            status=int(status == 0), cumulative_gas_used=cumulative, logs=len(logs),
            bloom='0x'+receipt_bloom.hex(), receipt_2718='0x'+encoded.hex()))
    root, aggregate_bloom = audit.indexed_root(receipts), block_bloom.to_bytes(256, 'big')
    complete = len(claims) == 30
    if complete:
        require(root == encoding.hex_bytes(bundle['block']['receiptsRoot'], 32), 'header receipt root mismatch')
        require(aggregate_bloom == encoding.hex_bytes(bundle['block']['logsBloom'], 256), 'header block bloom mismatch')
        require(cumulative == encoding.number(bundle['block']['gasUsed']), 'header cumulative gas mismatch')
    return dict(receipts=records, receipt_trie_root='0x'+root.hex(), logs_bloom='0x'+aggregate_bloom.hex(),
        cumulative_gas_used=cumulative, checked_log_preimages=total_logs,
        checked_output_preimages=len(claims), checked_data_bytes=total_bytes,
        full_receipt_header_checked=complete, prefix_only=not complete)


def native_obligations(claims):
    # Copy the ACTUAL typed public fields unchanged; existing checker accepts
    # this NativeReceiptV1 representation through --input, never --host-input.
    fields = {'run', 'child', 'start_clock', 'end_clock', 'gas_in', 'gas_out', 'input_words', 'output_words'}
    receipts, runs, identities = [], set(), set()
    for claim in claims:
        rows = claim.get('native_receipts', [])
        require(isinstance(rows, list), 'native receipt array')
        run = uint(claim['admission']['run'], 64, 'claim run')
        for receipt in rows:
            require(isinstance(receipt, dict) and set(receipt) == fields, 'typed public native fields')
            for key in fields-{'input_words', 'output_words'}:
                uint(receipt[key], 64, key)
            require(receipt['run'] == run and claim['initial_next_owner'] <= receipt['child'] < claim['final_next_owner']
                and receipt['start_clock'] >= claim['admission']['initial_clock']
                and receipt['end_clock'] > receipt['start_clock'], 'public native owner/run/clock binding')
            for name, size in [('input_words', 16), ('output_words', 4)]:
                require(isinstance(receipt[name], list) and len(receipt[name]) == size, 'native public byte dimensions')
                for word in receipt[name]:
                    uint(word, 64, 'native word')
            identity = (run, receipt['child'], receipt['start_clock'])
            require(identity not in identities, 'duplicate native invocation')
            identities.add(identity)
            receipts.append(dict(receipt))
            runs.add(run)
            require(len(receipts) <= MAX_NATIVE_RECEIPTS, 'native receipt budget')
    return receipts, sorted(runs)


def withdrawal_completion(bundle, claims, forward, database, encoding, audit, trie, apply_withdrawals):
    rows = bundle['block']['withdrawals']
    require(isinstance(rows, list) and len(rows) == 16, 'exact pinned withdrawal count')
    encoded = []
    for row in rows:
        require(isinstance(row, dict) and set(row) == {'index', 'validatorIndex', 'address', 'amount'}, 'withdrawal fields')
        values = []
        for name in ('index', 'validatorIndex'):
            require(type(row[name]) in (str, int), 'withdrawal integer syntax')
            values.append(uint(encoding.number(row[name]), 64, name))
        address = bytes_hex(row['address'], encoding, 20)
        require(type(row['amount']) in (str, int), 'withdrawal amount syntax')
        amount = uint(encoding.number(row['amount']), 64, 'withdrawal amount')
        encoded.append(encoding.rlp([*values, address, amount]))
    root = audit.indexed_root(encoded)
    require(root == encoding.hex_bytes(bundle['block']['withdrawalsRoot'], 32), 'withdrawal indexed MPT commitment')
    if len(claims) != 30:
        return dict(commitment_checked=True, withdrawals_applied=False, final_state_root_checked=False,
            withdrawals_trie_root='0x'+root.hex(), reason='Apply only after the complete settled S30')
    updater = trie.UpdatableTrie(database)
    settled = bytes_hex(forward['settled_prefix_root'], encoding, 32)
    # Existing helper requires positive amounts and authenticates account
    # presence/absence at S30. Unsupported zero-amount cases stay rejected.
    final, statistics = apply_withdrawals(database, updater, settled, rows)
    require(final == encoding.hex_bytes(bundle['block']['stateRoot'], 32), 'post-withdrawal full state root mismatch')
    return dict(commitment_checked=True, withdrawals_applied=True, final_state_root_checked=True,
        withdrawals_trie_root='0x'+root.hex(), final_state_root='0x'+final.hex(),
        statistics=statistics, new_trie_nodes=updater.new_nodes)
