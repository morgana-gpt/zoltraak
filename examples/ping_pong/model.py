#!/usr/bin/env python3
"""Fit a+bN+cM+dNM, optionally adding N squared, and check holdout shapes."""
import argparse
import csv
import json
from pathlib import Path
import statistics


def fit(points, training, column, features):
    inputs = [features(n, m) for n, m in training]
    targets = [points[n, m][column] for n, m in training]
    dimensions = len(inputs[0])
    # Solve the small least-squares system with partial pivoting.
    matrix = [
        [sum(row[i] * row[j] for row in inputs) for j in range(dimensions)]
        + [sum(row[i] * value for row, value in zip(inputs, targets))]
        for i in range(dimensions)
    ]
    for i in range(dimensions):
        pivot = max(range(i, dimensions), key=lambda j: abs(matrix[j][i]))
        matrix[i], matrix[pivot] = matrix[pivot], matrix[i]
        scale = matrix[i][i]
        matrix[i] = [value / scale for value in matrix[i]]
        for j in range(dimensions):
            if i != j:
                scale = matrix[j][i]
                matrix[j] = [a - scale * b for a, b in zip(matrix[j], matrix[i])]
    return [row[-1] for row in matrix]


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("folder", nargs="?", default="execution-only")
    parser.add_argument("--quadratic", action="store_true")
    args = parser.parse_args()
    root = Path(__file__).resolve().parents[2]
    folder = root / ".local/ping-pong" / args.folder
    points = {}
    for path in folder.glob("*.csv"):
        with path.open() as source:
            rows = list(csv.DictReader(source))
        n, m = int(rows[0]["n"]), int(rows[0]["m"])
        points[n, m] = [
            statistics.median(float(row[key]) for row in rows)
            for key in ("native_ns", "wg1_ns")
        ]
    training = [(n, m) for n, m in points if n in (1, 4, 16) and m in (1, 4, 16)]
    if len(training) != 9:
        raise SystemExit("awaiting all nine training shapes")

    def features(n, m):
        return [1, n, m, n * m] + ([n * n] if args.quadratic else [])

    report = {}
    for column, label in enumerate(["native", "wg1"]):
        coefficients = fit(points, training, column, features)
        errors = {}
        for (n, m), row in sorted(points.items()):
            predicted = sum(a * b for a, b in zip(coefficients, features(n, m)))
            errors[f"{n},{m}"] = dict(
                measured=row[column], predicted=predicted,
                relative_error=predicted / row[column] - 1,
            )
        report[label] = dict(coefficients=coefficients, points=errors)
        terms = [f"{value:.3f}{name}" for value, name in zip(
            coefficients, ["", " N", " M", " NM", " N²"]
        )]
        print(f"{label}(N,M) = " + " + ".join(terms) + " ns")
        holdouts = [key for key in points if key not in training]
        for kind, keys in [("training", training), ("holdout", holdouts)]:
            residuals = [abs(errors[f"{n},{m}"]["relative_error"]) * 100 for n, m in keys]
            if residuals:
                print(kind, "max error %.2f%% median error %.2f%%" % (
                    max(residuals), statistics.median(residuals)
                ))
    filename = "model-quadratic.json" if args.quadratic else "model.json"
    (folder / filename).write_text(json.dumps(report, indent=2))


if __name__ == "__main__":
    main()
