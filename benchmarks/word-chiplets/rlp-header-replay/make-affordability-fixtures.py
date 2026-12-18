#!/usr/bin/env python3
"""Independent full ordinary-integer funding and gas-only debit oracle."""
import argparse
import json
import random
from pathlib import Path


def limbs(value, count=4):
    return [(value >> (64 * index)) & ((1 << 64) - 1) for index in range(count)]


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--output", type=Path, required=True)
    args = parser.parse_args()
    positives, negatives = [], []
    maximum = (1 << 256) - 1
    gas_max = (1 << 32) - 1

    def add(label, gas, cap, effective, value, balance, valid=True):
        max_cost, paid_cost = gas * cap, gas * effective
        admitted = gas <= gas_max and effective <= cap and max_cost + value <= balance
        assert admitted == valid, label
        case = dict(label=label, gas=gas, max_fee=limbs(cap), effective_price=limbs(effective),
                    message_value=limbs(value), balance=limbs(balance),
                    expected_max_cost=limbs(max_cost, 5), expected_paid_cost=limbs(paid_cost, 5),
                    required_cost=limbs(max_cost + value, 5))
        if valid:
            case["expected_results"] = limbs(paid_cost, 5) + limbs(balance - paid_cost)
        (positives if valid else negatives).append(case)

    add("zero-gas-and-cost", 0, 0, 0, 0, 0)
    add("zero-gas-all-price-bits-value-preserved", 0, maximum, maximum, maximum, maximum)
    add("all-price-bits-affordable-at-one-gas", 1, maximum, maximum, 0, maximum)
    add("maximum-fee-reservation-but-zero-effective-charge", 1, maximum, 0, 0, maximum)
    add("gas-charge-does-not-debit-message-value", 10, 9, 7, 100, 190)
    add("full-gas-bound-and-exact-funded-balance", gas_max, maximum // gas_max,
        maximum // gas_max, maximum % gas_max, maximum)
    add("maximum-word-value-and-no-gas-charge", gas_max, 0, 0, maximum, maximum)
    add("real-header-gas-prices-with-explicit-funded-balance", 198737, 54387353197,
        54387353197, 1510139554, 198737 * 54387353197 + 1510139554)
    for bit in range(256):
        add(f"funded-price-bit-{bit}", 1, 1 << bit, 1 << bit, 0, 1 << bit)
    rng = random.Random(0xAFF0D)
    for index in range(64):
        gas = rng.randrange(1, 1 << 32)
        value = rng.getrandbits(256)
        cap = rng.randrange((maximum - value) // gas + 1)
        effective = rng.randrange(cap + 1)
        required = gas * cap + value
        balance = required + rng.randrange(maximum - required + 1)
        add(f"independent-funded-{index}", gas, cap, effective, value, balance)
    add("effective-price-exceeds-cap", 1, 9, 10, 0, maximum, False)
    add("high-effective-price-limb-exceeds-cap-even-at-zero-gas", 0, 1, 1 << 255, 0, 0, False)
    add("full-high-product-cannot-fit-funded-balance", gas_max, maximum, 0, 0, maximum, False)
    add("high-paid-product-is-not-truncated", 2, maximum, maximum, 0, maximum, False)
    add("max-cost-plus-value-overflows256-without-wrapping", 1, maximum, 0, 1, maximum, False)
    add("maximum-message-value-overflows-funding-at-positive-cost", 1, 1, 1, maximum, maximum, False)
    add("one-unit-insufficient-gas-funding", 1, 1, 1, 0, 0, False)
    add("one-unit-insufficient-message-value-funding", 0, 0, 0, maximum, maximum - 1, False)
    add("gas-bit32-rejected-by-actual-product-receipt", 1 << 32, 0, 0, 0, 0, False)
    args.output.write_text(json.dumps(dict(positives=positives, negatives=negatives,
        scope="Pure complete-product funding and effective-gas-only debit arithmetic; explicit balance/context inputs, no account authority or state mutation"), indent=2) + "\n")


if __name__ == "__main__":
    main()
