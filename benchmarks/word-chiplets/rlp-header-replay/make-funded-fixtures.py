#!/usr/bin/env python3
"""Actual canonical envelope bytes plus independent conditional-funding oracle."""
import argparse
import hashlib
import importlib.util
import json
from pathlib import Path
import subprocess

HERE = Path(__file__).resolve().parent
ROOT = HERE.parents[2]


def module(name, path):
    spec = importlib.util.spec_from_file_location(name, path)
    result = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(result)
    return result


def limbs(value, count=4):
    return [(value >> (64 * index)) & ((1 << 64) - 1) for index in range(count)]


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--output", type=Path, required=True)
    args = parser.parse_args()
    rlp = module("header_fixture_reference", HERE / "make-fixtures.py")
    access = module("access_fixture_reference", HERE / "make-access-fixtures.py")
    source = subprocess.check_output(["git", "show", f"{rlp.CORPUS_COMMIT}:{rlp.CORPUS_PATH}"], cwd=ROOT)
    original = json.loads(source)
    raw = bytes.fromhex(original["signed_envelope"]["raw_signed_transaction"][2:])
    original_items = rlp.typed_plan(raw)
    original_fields = [raw[item["start"]:item["item_end"]] for item in original_items[1:]]
    fee_template = json.loads((HERE.parent / "tx-header-replay/mainnet-18884864-tx0.json").read_text())[0]
    base_fee = sum(fee_template["inputs"][f"base_fee_{i}"] << (64 * i) for i in range(4))
    maximum, positives, negatives = (1 << 256) - 1, [], []

    def encoded_integer(value):
        return rlp.string(value.to_bytes((value.bit_length() + 7) // 8, "big"))

    def add(label, cap=None, priority=None, value=None, balance=None, bonus=123456789, valid=True):
        fields = original_fields.copy()
        for index, replacement in [(2, priority), (3, cap), (6, value)]:
            if replacement is not None:
                fields[index] = encoded_integer(replacement)
        image = rlp.envelope(fields)
        items = rlp.typed_plan(image)
        payloads = [image[item["payload_start"]:item["item_end"]] for item in items[1:]]
        chain, nonce, tip, fee, gas = [int.from_bytes(payloads[index], "big") for index in range(5)]
        amount = int.from_bytes(payloads[6], "big")
        start = items[9]["payload_start"]
        addresses, keys = access.counts(image, start, items[9]["item_end"])
        data = payloads[7]
        zeros, nonzeros = data.count(0), len(data) - data.count(0)
        intrinsic = 21000 + 4 * zeros + 16 * nonzeros + 2400 * addresses + 1900 * keys
        floor = 21000 + 10 * (zeros + 4 * nonzeros)
        effective = base_fee + min(tip, fee - base_fee)
        max_cost, paid_cost = gas * fee, gas * effective
        supplied_balance = max_cost + amount + bonus if balance is None else balance
        assert supplied_balance <= maximum
        assert valid == (max_cost + amount <= supplied_balance)
        index = len(positives) + len(negatives)
        case = dict(label=label, kind="type2", raw=image.hex(), items=items,
                    owner=93000 + index, run=41, base_clock=100, final_clock=1000, inactive_max=True)
        if image == raw:
            case["original_transaction_hash"] = original["signed_envelope"]["transaction_hash"]
        case["source_fork"] = original["source_fork"]
        inputs = dict(fee_template["inputs"], nonce=nonce, gas_limit=gas,
                      data_zero_bytes=zeros, data_nonzero_bytes=nonzeros,
                      access_addresses=addresses, access_storage_keys=keys)
        for prefix, number in [("fee_cap", fee), ("priority_cap", tip)]:
            inputs.update({f"{prefix}_{i}":word for i, word in enumerate(limbs(number))})
        fee_results = [nonce + 1, gas - intrinsic, intrinsic, floor, len(data)] + limbs(effective)
        expected_header = fee_results + limbs(amount) + limbs(chain)
        result = dict(case=case, balance=limbs(supplied_balance), fee_fixture=dict(inputs=inputs, expected_results=fee_results),
                      original_signed_bytes_unchanged=image == raw, raw_sha256=hashlib.sha256(image).hexdigest(),
                      synthetic_variant_signature_unchecked=image != raw,
                      expected_max_cost=limbs(max_cost, 5), expected_paid_cost=limbs(paid_cost, 5),
                      expected_required_cost=limbs(max_cost + amount, 5), expected_header=expected_header)
        if valid:
            result["expected_results"] = expected_header + limbs(paid_cost, 5) + limbs(supplied_balance - paid_cost)
        (positives if valid else negatives).append(result)

    add("original-signed-envelope-funded")
    add("original-signed-envelope-consistently-changed-conditional-balance", bonus=123456789 + 999)
    add("actual-high-price-bytes-funded", cap=1 << 224, priority=1 << 224)
    add("actual-high-cap-bytes-low-effective-price-funded", cap=1 << 224, priority=0)
    add("actual-high-message-value-bytes-funded", value=1 << 224)
    gas = fee_template["inputs"]["gas_limit"]
    amount = int.from_bytes(raw[original_items[7]["payload_start"]:original_items[7]["item_end"]], "big")
    add("original-envelope-one-unit-underfunded", balance=gas * base_fee + amount - 1, valid=False)
    add("actual-full32-byte-effective-price-unfunded", cap=1 << 248, priority=1 << 248, balance=maximum, valid=False)
    add("actual-full32-byte-cap-unfunded-even-with-low-effective-price", cap=1 << 248, priority=0, balance=maximum, valid=False)
    add("actual-cost-plus-value-crosses-bit256", cap=maximum // gas, priority=0, balance=maximum, valid=False)
    args.output.write_text(json.dumps(dict(positives=positives, negatives=negatives,
        original_raw_sha256=hashlib.sha256(raw).hexdigest(), corpus_commit=rlp.CORPUS_COMMIT,
        corpus_path=rlp.CORPUS_PATH, corpus_vector_sha256=hashlib.sha256(source).hexdigest(),
        scope="Actual immutable envelope bytes bind funding arithmetic against explicit balance context. Synthetic high-value/price variants retain signature fields without re-signing; neither signatures, account state nor transaction validity are claimed."), indent=2) + "\n")


if __name__ == "__main__":
    main()
