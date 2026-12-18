#!/usr/bin/env python3
"""Witness choices and independent byte offsets, never a circuit predicate."""
import argparse
import hashlib
import json
from pathlib import Path
import subprocess

CORPUS_COMMIT = "5d6c7abfdd1d5d49a5b8658d9702cb8abcfe2ee5"
CORPUS_PATH = "benchmarks/real-transactions/vectors/rsp-mainnet-18884864-tx0-header.json"


def header(raw, start):
    prefix = raw[start]
    if prefix < 128:
        return dict(shape="singleton", payload_start=start, payload_length=1,
                    item_end=start + 1, is_list=0, first_payload_byte=prefix)
    is_list = int(prefix >= 192)
    length_bits = prefix - (192 if is_list else 128)
    if length_bits < 56:
        payload_start, length, shape = start + 1, length_bits, "short"
    else:
        count = length_bits - 55
        payload_start = start + 1 + count
        length = int.from_bytes(raw[start + 1:payload_start], "big")
        shape = "long"
    return dict(shape=shape, payload_start=payload_start, payload_length=length,
                item_end=payload_start + length, is_list=is_list,
                first_payload_byte=raw[payload_start] if length and payload_start < len(raw) else 0)


def result(record):
    return [record[name] for name in ("payload_start", "payload_length", "item_end", "is_list", "first_payload_byte")]


def typed_plan(raw):
    outer = header(raw, 1)
    cursor = outer["payload_start"]
    items = [dict(start=1, container_end=len(raw), **outer)]
    for _ in range(12):
        item = header(raw, cursor)
        items.append(dict(start=cursor, container_end=outer["item_end"], **item))
        cursor = item["item_end"]
    if cursor != outer["item_end"]:
        raise ValueError("Fixture does not contain exactly twelve field items")
    return items


def length_prefix(length, base):
    if length < 56:
        return bytes([base + length])
    encoded = length.to_bytes((length.bit_length() + 7) // 8, "big")
    return bytes([base + 55 + len(encoded)]) + encoded


def string(payload):
    if len(payload) == 1 and payload[0] < 128:
        return payload
    return length_prefix(len(payload), 128) + payload


def envelope(fields):
    body = b"".join(fields)
    return b"\x02" + length_prefix(len(body), 192) + body


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--output", required=True, type=Path)
    args = parser.parse_args()
    root = Path(__file__).resolve().parents[3]
    original_bytes = subprocess.check_output(["git", "show", f"{CORPUS_COMMIT}:{CORPUS_PATH}"], cwd=root)
    original = json.loads(original_bytes)
    raw = bytes.fromhex(original["signed_envelope"]["raw_signed_transaction"][2:])
    assert len(raw) == 964 and raw[0] == 2
    real_items = typed_plan(raw)
    assert [(item["start"], item["payload_start"], item["payload_length"], item["item_end"]) for item in real_items] == [
        (1,4,960,964),(4,4,1,5),(5,6,2,8),(8,9,5,14),(14,15,5,20),(20,21,3,24),
        (24,25,20,45),(45,46,4,50),(50,52,59,111),(111,114,783,897),(897,898,0,898),
        (898,899,32,931),(931,932,32,964)]
    positives = [dict(label="original-mainnet-18884864-tx0", kind="type2", raw=raw.hex(), items=real_items,
                      original_transaction_hash=original["signed_envelope"]["transaction_hash"], original_fork=original["source_fork"])]
    negatives = []

    def item_case(label, encoded, start=0, shape=None, valid=True, container_end=None, inactive_max=False):
        data = bytes([0x55]) * start + encoded
        item = header(data, start)
        if shape is not None:
            item["shape"] = shape
        entry = dict(label=label, kind="item", raw=data.hex(), start=start,
                     container_end=len(data) if container_end is None else container_end,
                     expected=result(item), shape=item["shape"], inactive_max=inactive_max)
        (positives if valid else negatives).append(entry)

    for alignment in range(4):
        start = 8 * alignment
        item_case(f"singleton-alignment-{alignment}", b"\x42", start)
        item_case(f"short-string-alignment-{alignment}", b"\x82\x12\x34", start)
        item_case(f"long-string-alignment-{alignment}", b"\xb8\x38" + b"\xa5" * 56, start)
    item_case("short-list-kind", b"\xc1\x80", 31)
    item_case("long-list-kind", b"\xf8\x38" + b"\x80" * 56, 31)
    item_case("empty-at-last-physical-byte-max-inactive-advice", b"\x80", 31, inactive_max=True)
    item_case("singleton-zero-is-valid-byte-string", b"\x00", 31, inactive_max=True)
    item_case("single-high-byte-short-string", b"\x81\x80", 31)
    item_case("one-byte-short-string-must-be-singleton", b"\x81\x7f", 31, valid=False)
    item_case("long-string-length-below56", b"\xb8\x37" + b"\x80" * 55, valid=False)
    item_case("long-list-leading-zero-length", b"\xf9\x00\x38" + b"\x80" * 56, valid=False)
    item_case("long-length-of-length-zero", b"\xb7" + b"\x80" * 55, shape="long", valid=False)
    item_case("short-shape-cannot-claim-long-prefix", b"\xb8\x38" + b"\x80" * 56, shape="short", valid=False)
    item_case("singleton-cannot-claim-prefixed-empty", b"\x80", shape="singleton", valid=False)
    item_case("truncated-header-length", b"\xb9\x01", valid=False)
    item_case("overflowing-full64-payload-end", b"\xbf" + b"\xff" * 8, valid=False)
    item_case("item-exceeds-containing-payload", b"\x82\xaa\xbb", container_end=2, valid=False)
    item_case("container-exceeds-original-envelope", b"\x42", container_end=2, valid=False)

    encoded_fields = [raw[item["start"]:item["item_end"]] for item in real_items[1:]]
    for label, index, replacement in [
        ("integer-zero-must-use-empty-string",0,b"\x00"),
        ("nonce-leading-zero",1,b"\x82\x00\xef"),
        ("nonce-more-than-eight-bytes",1,string(b"\x01"*9)),
        ("destination-length19",5,string(b"\x11"*19)),
        ("parity-is-not-two",9,b"\x02"),
        ("fee-cannot-be-list",3,b"\xc0"),
        ("signature-r-must-be-nonempty",10,b"\x80"),
    ]:
        fields = list(encoded_fields)
        fields[index] = replacement
        data = envelope(fields)
        negatives.append(dict(label=label,kind="type2",raw=data.hex(),items=typed_plan(data)))
    data = b"\x01" + raw[1:]
    negatives.append(dict(label="type-byte-must-be02",kind="type2",raw=data.hex(),items=typed_plan(data)))
    data = raw + b"\x00"
    negatives.append(dict(label="outer-list-must-exhaust-envelope",kind="type2",raw=data.hex(),items=typed_plan(data)))
    for index, entry in enumerate(positives + negatives):
        entry.update(owner=41000+index, run=19, base_clock=100, final_clock=200)
    document = dict(corpus_commit=CORPUS_COMMIT,corpus_path=CORPUS_PATH,
                    corpus_vector_sha256=hashlib.sha256(original_bytes).hexdigest(),
                    original_raw_sha256=hashlib.sha256(raw).hexdigest(),
                    original_type2_result=[114]+[value for item in real_items[1:] for value in (item["payload_start"],item["payload_length"])]+[0],
                    positives=positives, negatives=negatives,
                    scope="Canonical item headers and bounded type-2 field views only; child access-list traversal, complete integer decoding, chain/signature/state/admission remain separate")
    args.output.write_text(json.dumps(document,indent=2)+"\n")


if __name__ == "__main__":
    main()
