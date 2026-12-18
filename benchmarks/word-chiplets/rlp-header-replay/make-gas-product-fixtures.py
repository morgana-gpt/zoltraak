#!/usr/bin/env python3
"""Independent ordinary-integer oracle for the complete 288-bit product."""
import argparse
import json
import random
from pathlib import Path


def limbs(value, count):
    return [(value >> (64 * index)) & ((1 << 64) - 1) for index in range(count)]


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--output", type=Path, required=True)
    args = parser.parse_args()
    positives, negatives = [], []
    gas_max, price_max = (1 << 32) - 1, (1 << 256) - 1

    def add(label, gas, price, valid=True):
        case = dict(label=label, gas=gas, price=limbs(price, 4),
                    expected_product=limbs(gas * price, 5))
        (positives if valid else negatives).append(case)

    for gas, price in [(0, 0), (0, price_max), (gas_max, 0), (1, 1),
                       (1, price_max), (gas_max, 1), (gas_max, price_max),
                       (2, 1 << 255), (1 << 31, 1 << 255),
                       (198737, 54387353197)]:
        add(f"edge-gas-{gas}-price-{price}", gas, price)
    for bit in range(256):
        add(f"price-bit-{bit}", gas_max, 1 << bit)
    for bit in range(32):
        add(f"gas-bit-{bit}", 1 << bit, price_max)
    rng = random.Random(0x324256)
    for index in range(64):
        add(f"independent-random-{index}", rng.getrandbits(32), rng.getrandbits(256))
    add("gas-bit32-is-not-silently-truncated", 1 << 32, price_max, False)
    add("gas-high-word-bits-are-not-silently-truncated", (1 << 64) - 1, price_max, False)
    args.output.write_text(json.dumps(dict(positives=positives, negatives=negatives,
        scope="Exact ordinary gas_u32 × price_u256 → five complete little-endian 64-bit limbs; no state, affordability or prepayment"), indent=2) + "\n")


if __name__ == "__main__":
    main()
