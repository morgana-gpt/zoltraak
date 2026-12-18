#!/usr/bin/env python3
"""Independent byte-slice reference for bounded full-width uint64 loads."""
import argparse
import json
from pathlib import Path


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--output", type=Path, required=True)
    args = parser.parse_args()
    positives, negatives = [], []
    pattern = bytes((index * 73 + 19) % 256 for index in range(64))

    def add(label, image, start, length, valid=True):
        case = dict(label=label, raw=image.hex(), start=start, length=length,
                    expected_value=int.from_bytes(image[start:start + length], "big") if valid else None,
                    owner=62000 + len(positives) + len(negatives), run=23,
                    base_clock=100, final_clock=200, inactive_max=True)
        (positives if valid else negatives).append(case)

    for start in range(32):
        for length in range(1, 9):
            add(f"offset-{start}-length-{length}", pattern, start, length)
    for image, start in [(b"", 0), (pattern[:8], 0), (pattern[:8], 8), (pattern[:32], 32), (pattern, 64)]:
        add(f"empty-image-{len(image)}-start-{start}", image, start, 0)
    add("all64-bits-maximal", b"\xff" * 8, 0, 8)
    add("last-aligned-word-full64", b"\x11" * 24 + b"\xff" * 8, 24, 8)
    add("last-byte-high-bit-no-sentinel", b"\x11" * 31 + b"\x80", 31, 1)
    add("two-selected-bytes-cross-physical-cell", b"\x11" * 31 + b"\xff\xfe", 31, 2)
    add("leading-zero-is-allowed-for-generic-byte-view", b"\x00\x01\x02\x03", 0, 4)
    add("length-nine-is-not-truncated", pattern, 0, 9, False)
    add("high-length-bits-are-not-projected-away", pattern, 0, (1 << 32) + 2, False)
    add("selected-range-exceeds-exact-image", pattern[:8], 7, 2, False)
    add("empty-view-past-exact-image", pattern[:8], 9, 0, False)
    args.output.write_text(json.dumps(dict(positives=positives, negatives=negatives,
        scope="Generic bounded byte decoding; canonical RLP minimality is enforced separately by the type2 header caller"), indent=2) + "\n")


if __name__ == "__main__":
    main()
