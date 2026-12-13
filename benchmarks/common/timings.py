import json
import re


def tiled(raw, backend, lc, threads):
    data = json.loads((raw / f"ours_{backend}_{lc}_{threads}.json").read_text())
    rows = []
    for run in data["runs"]:
        def span(name):
            return run["profile"].get(name, [0, 0])[1]

        commit = span("Tiled commitment")
        layer = span("Tiled common quadratic layer")
        scatter = span("Tiled scatter and linear maps")
        contraction = span("Tiled universal contraction")
        check = scatter + layer + contraction
        opening = span("Initial tiling") + span("Tiled PCS opening")
        rows.append(dict(
            witness=run["witness_ms"] + run["pack_ms"], commit=commit,
            check=check, opening=opening, prove=run["prove_ms"],
            other=run["prove_ms"] - commit - check - opening,
            verify=run["verify_ms"], proof=run["proof_bytes"],
            layer=layer, linear=scatter + contraction,
        ))
    return rows


def flock(raw, zerocheck, lc, threads):
    trace = (raw / f"flock_{zerocheck}_{lc}_{threads}.err").read_text()
    rows = []
    for chunk in re.split(r"^RUN \d+\n", trace, flags=re.M)[2:]:
        def timing(pattern):
            match = re.search(pattern + r"[^\n]*?:\s*([\d.]+) ms", chunk)
            return float(match.group(1)) if match else 0.0

        total = float(re.search(r"\[prove_union\] TOTAL\s+([\d.]+) ms", chunk).group(1))
        witness = timing(r"\[prove_union\] witgen")
        commit = timing(r"\[prove_union\] compact q") + timing(r"\[prove_union\] commit")
        check = timing(r"\[prove_union\] boolean zerocheck \+ lincheck")
        opening = timing(r"\[prove_union\] open \(")
        rows.append(dict(
            witness=witness, commit=commit, check=check, opening=opening,
            prove=total - witness, other=total - witness - commit - check - opening,
            zerocheck=timing(r"\[prove_union\]   zerocheck"),
            lincheck=timing(r"\[prove_union\]   lincheck"),
            ligerito=timing(r"ligerito::recursive_prover_with_basis"),
        ))
    return rows
