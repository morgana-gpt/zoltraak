import csv
import tempfile
import unittest
from pathlib import Path

from summarize_proofs import intervals, measured, summaries


def timing(block, trial, gas, elapsed):
    return {
        "block_number": block, "gas_used": gas, "trial": trial,
        "Block to proof": elapsed, "Block prover": 50,
        "Tiled paired Keccak rounds 11 through 1": 7,
        "Tiled packed Keccak base with R1CS": 10,
        "Common rounds inside Keccak base": 6,
        "Mul256 reduction": 20, "Mul256 to binary": 9, "Prove GKR": 8,
        "Common Boolean preparation": 1, "Common component RS64 projection": 2,
        "Common Boolean rounds": 3, "Common RS64 component normalization": 4,
        "Tiled upper product tree": 4, "Tiled product preparation": 5,
        "Common product rounds": 2, "Common field setup": "0.000001",
        "Common field rounds": "0.000003",
    }


class ProofSummaryTest(unittest.TestCase):
    def setUp(self):
        temp = tempfile.TemporaryDirectory()
        self.addCleanup(temp.cleanup)
        self.root = Path(temp.name)
        self.rows = [timing(1, 0, 100_000, 900), timing(2, 0, 750_000, 900),
                     timing(1, 1, 100_000, 100), timing(2, 1, 750_000, 250)]

    def write(self, name, rows):
        path = self.root / name
        with path.open("w", newline="") as stream:
            writer = csv.DictWriter(stream, list(rows[0]))
            writer.writeheader()
            writer.writerows(rows)
        return path

    def test_nested_work_and_native_field_setup(self):
        self.assertEqual(intervals(self.rows[2]), (100_000_000, 50_000_000, 11_000_000,
                                                  9_000_000, 10_000_000, 7_000_000, 4))
        data = measured([self.write("calls.csv", self.rows)])
        phases = list(summaries(*data, True))
        self.assertAlmostEqual(sum(r["pct_prover"] for r in phases), 100)
        self.assertAlmostEqual(sum(r["pct_witness_and_proof"] for r in phases), 100)
        self.assertAlmostEqual(phases[-1]["prover_seconds_per_pass"], .025999992, places=10)
        self.assertAlmostEqual(phases[-1]["seconds_per_pass"], .275999992, places=10)

    def test_reverse_order_warmup_and_unequal_gas(self):
        forward = self.write("first.csv", self.rows)
        second = [self.rows[1], self.rows[0], self.rows[3], timing(1, 1, 100_000, 300)]
        data = measured([forward, self.write("second.csv", second)])
        result, = summaries(*data, False)
        self.assertEqual(result["measured_proofs"], 4)
        self.assertEqual(result["worst_mgas_per_s"], .5)
        self.assertEqual(result["best_mgas_per_s"], 3)
        self.assertEqual(result["average_mgas_per_s"], 1.75)
        self.assertEqual(result["median_mgas_per_s"], 1.75)
        self.assertAlmostEqual(result["sustained_mgas_per_s"], .850 / .450)
        self.assertAlmostEqual(result["prover_ns_per_gas"], 200_000_000 / 1_700_000)
        self.assertAlmostEqual(result["witness_proof_ns_per_gas"], 900_000_000 / 1_700_000)

    def test_empty_blocks_have_no_cost_per_gas(self):
        rows = [dict(row, gas_used=0) for row in self.rows]
        summary, = summaries(*measured([self.write("empty.csv", rows)]), False)
        self.assertEqual(summary["sustained_mgas_per_s"], 0)
        self.assertIsNone(summary["prover_ns_per_gas"])
        self.assertIsNone(summary["witness_proof_ns_per_gas"])

    def test_combined_runs_keep_witness_worker_counts_separate(self):
        rows = [dict(r, physical_cores=24, witness_workers=workers, run=run)
                for workers in (24, 12) for run in (1, 2) for r in self.rows]
        data = measured([self.write("trials.csv", rows)])
        stats = list(summaries(*data, False))
        self.assertEqual([r["witness_workers"] for r in stats], ["24", "12"])
        self.assertTrue(all(r["measured_proofs"] == 4 for r in stats))
        with self.assertRaises(ValueError):
            measured([self.write("missing_pass.csv", rows[:-2])])

    def test_inconsistent_calls(self):
        for rows in (self.rows[:2], self.rows[2:], self.rows[:-1], self.rows + [self.rows[2]],
                     self.rows[:2] + [dict(r, trial=2) for r in self.rows[2:]],
                     self.rows[:-1] + [timing(2, 1, 123, 250)]):
            with self.assertRaises(ValueError):
                measured([self.write("invalid.csv", rows)])
        for name, value in (("Common rounds inside Keccak base", 11),
                            ("Block prover", 20), ("Common Boolean rounds", -1)):
            with self.assertRaises(ValueError):
                intervals({**self.rows[2], name: value})


if __name__ == "__main__":
    unittest.main()
