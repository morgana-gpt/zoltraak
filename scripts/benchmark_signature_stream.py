"""Measure concurrent SHA-256 + P-256 batches using warmed signature_cost processes."""

import argparse
import csv
import os
from pathlib import Path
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


def consume(process, batch, trials):
    for trial in range(1, trials + 1):
        read_trial(process, batch, trial)
    return time.monotonic_ns()


def measure(args, streams, inputs):
    count, remainder = divmod(len(inputs), 160 * streams)
    width, unused = divmod(len(args.cpus), streams)
    if remainder or unused or width == 0 or not count or count % args.batch:
        raise ValueError("divide cores and full batches evenly among the streams")
    trials = count // args.batch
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
                    str(args.batch),
                ]
                env = dict(
                    os.environ,
                    P256_INPUTS=str(path),
                    SIGNATURE_SYNC="1",
                    SIGNATURE_OFFSET=str(i * count),
                    RAYON_NUM_THREADS=str(width),
                )
                processes.append(
                    subprocess.Popen(
                        command, env=env, text=True, stdin=subprocess.PIPE, stdout=subprocess.PIPE
                    )
                )
            for p in processes:
                if not p.stdout.readline().startswith("workload,count,trial,"):
                    raise RuntimeError(f"missing header from worker {p.pid}")
                read_trial(p, args.batch, 0)
            if b"".join(part.read_bytes() for part in parts) != inputs:
                raise ValueError("worker fixtures differ from the reference stream")
            with ThreadPoolExecutor(max_workers=streams) as pool:
                start = time.monotonic_ns()
                for p in processes:
                    p.stdin.write("1")
                    p.stdin.flush()
                done = [pool.submit(consume, p, args.batch, trials) for p in processes]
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
        f"{len(args.cpus)},{streams},{args.batch},{total},{elapsed * 1000:.6f},"
        f"{total / elapsed:.3f}",
        flush=True,
    )


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("binary", type=Path)
    parser.add_argument("inputs", type=Path, help="signature_cost fixtures output")
    parser.add_argument("--batch", type=int, default=64)
    parser.add_argument("--streams", type=int, nargs="+", default=[1, 2, 4])
    args = parser.parse_args()
    if args.batch <= 0 or min(args.streams) <= 0:
        parser.error("batch and stream counts must be positive")
    args.binary = args.binary.resolve()
    args.cpus = sorted(os.sched_getaffinity(0))
    inputs = args.inputs.read_bytes()
    print("threads,streams,batch,verified,wall_ms,verified_per_s", flush=True)
    for n in args.streams:
        measure(args, n, inputs)


if __name__ == "__main__":
    main()
