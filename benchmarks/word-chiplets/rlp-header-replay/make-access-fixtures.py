#!/usr/bin/env python3
"""Independent canonical RLP access-list reference and malformed byte images."""
import argparse
import json
from pathlib import Path


def encode(value):
    if isinstance(value, list):
        payload = b"".join(map(encode, value))
        offset = 192
    else:
        payload, offset = bytes(value), 128
        if len(payload) == 1 and payload[0] < 128:
            return payload
    if len(payload) < 56:
        return bytes([offset + len(payload)]) + payload
    size = len(payload).to_bytes((len(payload).bit_length() + 7) // 8, "big")
    return bytes([offset + 55 + len(size)]) + size + payload


def header(image, cursor, end):
    if not cursor < end <= len(image):
        raise ValueError("header containment")
    prefix = image[cursor]
    if prefix < 128:
        return cursor, cursor + 1, False
    is_list = prefix >= 192
    kind = 192 if is_list else 128
    short = prefix - kind
    if short < 56:
        start, length = cursor + 1, short
        if not is_list and length == 1 and start < len(image) and image[start] < 128:
            raise ValueError("noncanonical short singleton")
    else:
        count = short - 55
        raw = image[cursor + 1:cursor + 1 + count]
        if len(raw) != count or not raw or raw[0] == 0:
            raise ValueError("length minimality")
        start, length = cursor + 1 + count, int.from_bytes(raw, "big")
        if length < 56:
            raise ValueError("long form for a short payload")
    if start + length > end:
        raise ValueError("item exceeds its container")
    return start, start + length, is_list


def counts(image, cursor, end):
    addresses = keys = 0
    while cursor < end:
        entry_start, entry_end, entry_list = header(image, cursor, end)
        if not entry_list:
            raise ValueError("entry must be a list")
        address_start, address_end, address_list = header(image, entry_start, entry_end)
        if address_list or address_end - address_start != 20:
            raise ValueError("address must be a 20-byte string")
        key_start, key_end, key_list = header(image, address_end, entry_end)
        if not key_list or key_end != entry_end:
            raise ValueError("entry must contain exactly address and key list")
        while key_start < key_end:
            start, next_key, is_list = header(image, key_start, key_end)
            if is_list or next_key - start != 32:
                raise ValueError("key must be a 32-byte string")
            keys += 1
            key_start = next_key
        addresses += 1
        cursor = entry_end
    if cursor != end:
        raise ValueError("unconsumed trailing bytes")
    return addresses, keys


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--output", type=Path, required=True)
    args = parser.parse_args()
    positives, negatives = [], []
    zero_address, zero_key = bytes(20), bytes(32)
    address = bytes(range(20))
    key = bytes(range(32))

    def add(label, payload, offset=0, valid=True, clock=100, extra_end=0):
        # Padding here is explicit admitted image data, not an assumed sentinel.
        image = b"\x55" * offset + payload + bytes(128)
        end = offset + len(payload) + extra_end
        case = dict(label=label, raw=image.hex(), start=offset, end=end,
                    owner=81000 + len(positives) + len(negatives), run=31,
                    base_clock=clock, final_clock=(1 << 64) - 1, inactive_max=True)
        try:
            addresses, keys = counts(image, offset, end)
            parsed = True
        except ValueError:
            parsed = False
        if valid:
            assert parsed
            case["expected"] = [clock + keys + 4 * addresses + 1, addresses, keys]
        else:
            assert not parsed or clock == (1 << 64) - 1 or end > len(image)
        (positives if valid else negatives).append(case)

    duplicate = b"".join(map(encode, [[address, [key, key]], [address, [zero_key]]]))
    for offset in range(32):
        add(f"duplicate-occurrences-offset-{offset}", duplicate, offset)
    add("empty-access-payload", b"")
    add("all-zero-address-and-key", encode([zero_address, [zero_key]]), 31)
    add("leading-zero-address-and-empty-key-list", encode([address, []]), 7)
    add("empty-key-lists-and-repeated-zero-address", encode([zero_address, []]) * 2, 23)
    # Exactly the image end for the empty base case; no history/sentinel needed.
    positives.append(dict(label="empty-at-exact-image-end", raw="55", start=1, end=1,
        owner=81998, run=31, base_clock=100, final_clock=200, inactive_max=True, expected=[101, 0, 0]))

    # Invalid shapes retain finite actual bytes for every attempted header read.
    add("entry-is-string", encode(encode(address) + encode([])), valid=False)
    add("address-is-list", encode([[b"a"], []]), valid=False)
    add("address-length19", encode([bytes(19), []]), valid=False)
    add("address-length21", encode([bytes(21), []]), valid=False)
    add("keys-is-string", encode([address, b""]), valid=False)
    add("key-is-list", encode([address, [[zero_key]]]), valid=False)
    add("key-length31", encode([address, [bytes(31)]]), valid=False)
    add("key-length33", encode([address, [bytes(33)]]), valid=False)
    add("entry-third-child", encode([address, [], b""]), valid=False)
    add("entry-missing-key-list", encode([address]), valid=False)
    add("entry-missing-both-children", encode([]), valid=False)
    add("key-item-truncated-by-container", encode([address, [zero_key]])[:-1], valid=False)
    add("trailing-singleton-after-entry", encode([address, []]) + b"\x00", valid=False)
    add("noncanonical-address-length-prefix", b"\xd7\xb8\x14" + address + b"\xc0", valid=False)
    add("empty-clock-overflow", b"", valid=False, clock=(1 << 64) - 1)
    negatives.append(dict(label="empty-payload-past-image", raw="55", start=2, end=2,
        owner=81999, run=31, base_clock=100, final_clock=200, inactive_max=True))
    args.output.write_text(json.dumps(dict(positives=positives, negatives=negatives,
        scope="Actual recursive access-list occurrence counts; fixed-width zero bytes and duplicates are valid. No warmth population or transaction admission."), indent=2) + "\n")


if __name__ == "__main__":
    main()
