#!/usr/bin/env python3
"""Specialize N and M, check operation counts, and save paired timings."""
import json
import os
from pathlib import Path
import re
import shutil
import subprocess
import sys

ROOT = Path(__file__).resolve().parents[2]
OUTPUT = ROOT / ".local/ping-pong" / (
    sys.argv[1] if len(sys.argv) > 1 else "execution-only"
)
TRAINING = [(n, m) for n in (1, 4, 16) for m in (1, 4, 16)]
HOLDOUT = [(2, 2), (8, 8), (2, 8), (8, 2), (3, 3), (7, 5)]


def measure_case(n, m):
    env = dict(
        os.environ,
        PING_PONG_N=str(n),
        PING_PONG_M=str(m),
        CARGO_TARGET_DIR=str(ROOT / "target"),
    )
    with (OUTPUT / f"build-{n}-{m}.log").open("w") as log:
        for command in [
            ["cargo", "xtask", "codegen", "ping_pong"],
            ["cargo", "build", "--release", "--locked", "--manifest-path",
             "examples/ping_pong/Cargo.toml"],
        ]:
            subprocess.run(command, cwd=ROOT, env=env, stdout=log, stderr=log, check=True)
    executable = OUTPUT / f"case-{n}-{m}"
    shutil.copy2(ROOT / "target/release/ping_pong-example", executable)
    generated = (ROOT / ".local/ping_pong-wg1-witness/src/lib.rs").read_text()
    plans = re.findall(
        r"Plan\{input_words:(\d+).*?advice_words:(\d+).*?groups:(\d+)", generated
    )
    assert len(plans) == 3
    assert [int(groups) for _, _, groups in plans] == [2, n + 1, n + 1]
    assert sum(int(groups) for _, _, groups in plans) == 2 * n + 4
    assert sum(int(inputs) + int(advice) for inputs, advice, _ in plans) == (
        4 * m + 8 * n
    )
    assert "permutation" not in generated
    assert generated.count("::publish::invoke_native(") == 2 * n - 1
    assert generated.count("::publish_seed::invoke_native(") == 1
    assert generated.count("::subscribe::invoke_native(") == 2 * n
    metadata = dict(n=n, m=m, plans=plans)
    (OUTPUT / f"counts-{n}-{m}.json").write_text(json.dumps(metadata))
    with (OUTPUT / f"{n}-{m}.csv").open("w") as output:
        for launch in range(3):
            text = subprocess.check_output(
                ["taskset", "-c", "2", str(executable)], cwd=ROOT, env=env, text=True
            )
            if launch:
                text = "\n".join(text.splitlines()[1:]) + "\n"
            output.write(text)
    print(n, m, "done", flush=True)


if __name__ == "__main__":
    OUTPUT.mkdir(parents=True, exist_ok=True)
    for n, m in TRAINING + HOLDOUT:
        measure_case(n, m)
    # Restore the caller's specialization after changing N,M in child processes.
    subprocess.run(
        ["cargo", "xtask", "codegen", "ping_pong"], cwd=ROOT, check=True
    )
