"""Measure independent signature streams or split fixed groups into parallel proofs.

--batch N gives each worker N signatures per proof and a separate input range.
--group-size N splits every consecutive group of N across workers, launching
the next group only when all proofs for the current group have verified.
"""

import argparse
import csv
import math
import os
from pathlib import Path
import statistics
import subprocess
import tempfile
import time
from concurrent.futures import ThreadPoolExecutor


def read_trial(process, batch, trial):
    line = process.stdout.readline()
    if not line:
        raise RuntimeError(f"worker {process.pid} exited before trial {trial}")
    row = next(csv.reader([line]))
    if len(row) != 10 or row[:3] != ["sha256-p256", str(batch), str(trial)]:
        raise ValueError(f"unexpected row from worker {process.pid}: {line!r}")
    return int(row[-1])


def consume(process, batch, trials):
    for trial in range(1, trials + 1):
        read_trial(process, batch, trial)
    return time.monotonic_ns()


def check_inputs(parts, inputs, batch, grouped):
    chunks = [part.read_bytes() for part in parts]
    if grouped:
        width = 160 * batch
        if any(len(chunk) != len(inputs) // len(parts) for chunk in chunks):
            raise ValueError("worker fixture count differs from the reference stream")
        chunks = [
            chunk[start : start + width]
            for start in range(0, len(chunks[0]), width)
            for chunk in chunks
        ]
    if b"".join(chunks) != inputs:
        raise ValueError("worker fixtures differ from the reference stream")


def measure_groups(processes, batch, trials):
    # All processes receive their next slice only after the slowest member
    # of the previous group has finished verification.
    proof_bytes = 0
    durations = []
    start = previous = time.monotonic_ns()
    for trial in range(1, trials + 1):
        for p in processes:
            p.stdin.write("1")
            p.stdin.flush()
        proof_bytes += sum(read_trial(p, batch, trial) for p in processes)
        done = time.monotonic_ns()
        durations.append((done - previous) / 1e6)
        previous = done
    p95 = sorted(durations)[math.ceil(0.95 * trials) - 1]
    summary = (
        f",{batch * len(processes)},{trials * len(processes)},{proof_bytes},"
        f"{statistics.median(durations):.6f},{p95:.6f}"
    )
    return (previous - start) / 1e9, summary


def measure(args, streams, inputs):
    grouped = args.group_size is not None
    if grouped and args.group_size % streams:
        raise ValueError("divide each group evenly among the streams")
    batch = args.group_size // streams if grouped else args.batch
    count, remainder = divmod(len(inputs), 160 * streams)
    width, unused = divmod(len(args.cpus), streams)
    if remainder or unused or width == 0 or not count or count % batch:
        raise ValueError("divide cores and full batches evenly among the streams")
    trials = count // batch
    processes = []
    with tempfile.TemporaryDirectory() as tmp:
        parts = [Path(tmp) / f"{i}.bin" for i in range(streams)]
        try:
            for i, path in enumerate(parts):
                cpus = args.cpus[i * width : (i + 1) * width]
                command = [
                    "taskset",
                    "-c",
                    ",".join(map(str, cpus)),
                    str(args.binary),
                    str(width),
                    "stream",
                    "sha256-p256",
                    str(count),
                    str(batch),
                ]
                env = dict(
                    os.environ,
                    P256_INPUTS=str(path),
                    SIGNATURE_SYNC="1",
                    SIGNATURE_OFFSET=str(i * (batch if grouped else count)),
                    RAYON_NUM_THREADS=str(width),
                )
                if grouped:
                    env["SIGNATURE_GROUP_SIZE"] = str(args.group_size)
                else:
                    env.pop("SIGNATURE_GROUP_SIZE", None)
                processes.append(
                    subprocess.Popen(
                        command, env=env, text=True, stdin=subprocess.PIPE, stdout=subprocess.PIPE
                    )
                )
            for p in processes:
                if not p.stdout.readline().startswith("workload,count,trial,"):
                    raise RuntimeError(f"missing header from worker {p.pid}")
                read_trial(p, batch, 0)
            check_inputs(parts, inputs, batch, grouped)
            if grouped:
                elapsed, extra = measure_groups(processes, batch, trials)
            else:
                extra = ""
                with ThreadPoolExecutor(max_workers=streams) as pool:
                    start = time.monotonic_ns()
                    for p in processes:
                        p.stdin.write("1")
                        p.stdin.flush()
                    done = [pool.submit(consume, p, batch, trials) for p in processes]
                    elapsed = (max(f.result() for f in done) - start) / 1e9
            for p in processes:
                if p.wait():
                    raise RuntimeError(f"worker {p.pid} failed")
        finally:
            for p in processes:
                if p.poll() is None:
                    p.terminate()
                p.wait()
                p.stdin.close()
                p.stdout.close()
    total = streams * count
    print(
        f"{len(args.cpus)},{streams},{batch},{total},{elapsed * 1000:.6f},"
        f"{total / elapsed:.3f}{extra}",
        flush=True,
    )


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("binary", type=Path)
    parser.add_argument("inputs", type=Path, help="signature_cost fixtures output")
    sizes = parser.add_mutually_exclusive_group()
    sizes.add_argument("--batch", type=int, default=64, help="signatures per independent proof")
    sizes.add_argument(
        "--group-size", type=int,
        help="split each group across streams, waiting for all proofs before the next group",
    )
    parser.add_argument("--streams", type=int, nargs="+", default=[1, 2, 4])
    args = parser.parse_args()
    if (
        args.batch <= 0
        or min(args.streams) <= 0
        or (args.group_size is not None and args.group_size <= 0)
    ):
        parser.error("batch, group and stream counts must be positive")
    args.binary = args.binary.resolve()
    args.cpus = sorted(os.sched_getaffinity(0))
    inputs = args.inputs.read_bytes()
    header = "threads,streams,batch,verified,wall_ms,verified_per_s"
    if args.group_size is not None:
        header += ",group_size,proofs,proof_bytes,median_group_ms,p95_group_ms"
    print(header, flush=True)
    for n in args.streams:
        measure(args, n, inputs)


if __name__ == "__main__":
    main()
