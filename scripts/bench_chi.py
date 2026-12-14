#!/usr/bin/env python3
"""Compare Keccak GKR reductions on Linux. Run cargo xtask codegen first."""
import argparse
import csv
import io
import json
import os
from pathlib import Path
import statistics
import subprocess
import sys


def join(xs):
    return ",".join(map(str, xs))


def measure(args, target):
    env = dict(
        os.environ,
        RUSTFLAGS=target,
        CHI_LOG=join(args.log),
        CHI_DEPTH=join(args.depth),
        CHI_THREADS=str(len(args.cores)),
        CHI_REPS=str(args.reps),
        CHI_SKIP=str(args.skip),
    )
    # Build before applying the affinity mask. Keep Cargo's diagnostics on stderr.
    root = Path(__file__).resolve().parents[1]
    output = subprocess.check_output(
        ["cargo", "test", "--locked", "--release", "--lib", "--no-run",
         "--message-format=json-render-diagnostics"],
        cwd=root, env=env, text=True,
    )
    binary, = [m["executable"] for m in map(json.loads, output.splitlines())
               if m.get("executable") and m["target"]["name"] == "rcs"]
    print(binary, file=sys.stderr)
    os.sched_setaffinity(0, args.cores)
    run = subprocess.run(
        [binary, "chi::compare::bench_chi", "--ignored", "--nocapture"],
        cwd=root, env=env, text=True, stdout=subprocess.PIPE,
    )
    # libtest sometimes prefixes the first record with the test name.
    lines = [line[line.index("chi,"):] for line in run.stdout.splitlines() if "chi," in line]
    if run.returncode or len(lines) != 2 * args.reps * len(args.log) * len(args.depth):
        raise RuntimeError(run.stdout)
    lines = [f"{args.skip},{int(args.vpclmul)},{line}" for line in lines]
    header = "skip,vpclmul,tag,threads,log,depth,pair,order,method,layers_ns,total_ns,bytes"
    raw = "\n".join([header, *lines, ""])
    if args.csv:
        args.csv.write_text(raw)
    return list(csv.DictReader(io.StringIO(raw)))


def report(data, args):
    print("N depth   layers_ms(R/S)    total_ms(R/S)     bytes(R/S)    paired S/R (median, Q1-Q3)")
    for log in args.log:
        for depth in args.depth:
            rmfe, skip = [
                [r for r in data if int(r["log"]) == log and int(r["depth"]) == depth
                 and r["method"] == m] for m in ("rmfe", "skip")
            ]
            ratios = []
            for i, (a, b) in enumerate(zip(rmfe, skip, strict=True)):
                if (int(a["pair"]), int(b["pair"]), int(a["order"]), int(b["order"])) != (
                    i, i, i % 2, 1 - i % 2
                ) or any(int(row["threads"]) != len(args.cores) for row in (a, b)):
                    raise RuntimeError(f"unexpected pair {a}, {b}")
                ratios.append(int(b["total_ns"]) / int(a["total_ns"]))
            q1, med, q3 = statistics.quantiles(ratios, n=4, method="inclusive")

            def times(key):
                return "/".join(
                    f"{statistics.median(int(r[key]) for r in rs)/1e6:8.3f}" for rs in (rmfe, skip)
                )

            print(f"{1<<log:6} {depth:2}  {times('layers_ns')} {times('total_ns')}  "
                  f"{rmfe[0]['bytes']:>6}/{skip[0]['bytes']:>6}     {med:.3f} ({q1:.3f}-{q3:.3f})")


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--cores", type=int, nargs="+", default=[min(os.sched_getaffinity(0))])
    parser.add_argument("--log", type=int, nargs="+", default=[10, 12, 14], choices=range(9, 19))
    parser.add_argument("--depth", type=int, nargs="+", default=[3, 12, 24], choices=[3, 6, 12, 24])
    parser.add_argument("--skip", type=int, choices=[4, 5, 6], default=4,
                        help="unpacked ternary dimensions")
    parser.add_argument("--reps", type=int, default=10)
    parser.add_argument("--vpclmul", action="store_true", help="enable 256-bit carry-less products")
    parser.add_argument("--csv", type=Path, help="save paired raw samples")
    args = parser.parse_args()
    if any(len(set(xs)) != len(xs) for xs in (args.log, args.depth)):
        parser.error("batch sizes and depths must be unique")
    if args.reps < 2 or args.reps % 2:
        parser.error("use an even number of paired repetitions")
    if len(set(args.cores)) != len(args.cores) or not set(args.cores) <= os.sched_getaffinity(0):
        parser.error("select distinct available CPU numbers")
    flags = set(next(s for s in Path("/proc/cpuinfo").read_text().splitlines()
                     if s.startswith("flags")).split())
    required = {"avx2", "pclmulqdq", "bmi1", "bmi2", "fma", "f16c", "movbe"}
    if args.vpclmul:
        required.add("vpclmulqdq")
    if required - flags:
        parser.error(f"missing CPU features: {required - flags}")
    target = "-Ctarget-cpu=x86-64-v3 -Ctarget-feature=+pclmulqdq," + (
        "+vpclmulqdq" if args.vpclmul else "-vpclmulqdq")
    print(f"{target}, cores {args.cores}, skip {args.skip}, pairs {args.reps}", file=sys.stderr)
    report(measure(args, target), args)


if __name__ == "__main__":
    main()
