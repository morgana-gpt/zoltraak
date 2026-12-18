#!/usr/bin/env python3
"""Independent full-width byte-slice reference for the one-window reader."""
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
        value = int.from_bytes(image[start:start + length], "big") if valid else 0
        case = dict(label=label, raw=image.hex(), start=start, length=length,
                    expected_limbs=[(value >> (64 * index)) & ((1 << 64) - 1) for index in range(4)],
                    owner=72000 + len(positives) + len(negatives), run=29,
                    base_clock=100, final_clock=200, inactive_max=True)
        (positives if valid else negatives).append(case)

    for start in range(32):
        for length in range(1, 33):
            add(f"offset-{start}-length-{length}", pattern, start, length)
    for image, start in [(b"", 0), (pattern[:8], 0), (pattern[:8], 8), (pattern[:32], 32), (pattern, 64)]:
        add(f"empty-image-{len(image)}-start-{start}", image, start, 0)
    add("all256-bits-maximal", b"\xff" * 32, 0, 32)
    add("full32-byte-window-at-last-byte-offset", b"\x11" * 31 + b"\xff" * 32, 31, 32)
    add("only-the-highest-value-bit", b"\x80" + b"\x00" * 31, 0, 32)
    add("only-a-high-nonzero-limb", b"\x00" * 7 + b"\x01" + b"\x00" * 24, 0, 32)
    add("last-byte-no-sentinel", b"\x11" * 31 + b"\x80", 31, 1)
    add("two-selected-bytes-cross-partial-next-cell", b"\x11" * 31 + b"\xff\xfe", 31, 2)
    add("leading-zero-is-generic-byte-data", b"\x00\x01\x02\x03", 0, 4)
    add("length33-is-not-projected", pattern, 0, 33, False)
    add("high-length-bits-are-not-projected", pattern, 0, (1 << 32) + 16, False)
    add("selected-range-exceeds-exact-image", pattern[:8], 7, 2, False)
    add("empty-view-past-exact-image", pattern[:8], 9, 0, False)
    args.output.write_text(json.dumps(dict(positives=positives, negatives=negatives,
        scope="Generic full uint256 decoding of bounded byte views; RLP integer minimality remains the header caller's responsibility"), indent=2) + "\n")


if __name__ == "__main__":
    main()
