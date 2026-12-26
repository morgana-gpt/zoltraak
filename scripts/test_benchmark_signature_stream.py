import io
import unittest
from types import SimpleNamespace
from unittest.mock import Mock, patch

from benchmark_signature_stream import check_inputs, measure, measure_groups


class SignatureStreams(unittest.TestCase):
    def test_reassemble_consecutive_groups(self):
        records = [bytes([i]) * 160 for i in range(8)]
        parts = [Mock(), Mock()]
        parts[0].read_bytes.return_value = b"".join(records[0:2] + records[4:6])
        parts[1].read_bytes.return_value = b"".join(records[2:4] + records[6:8])
        reference = b"".join(records)
        check_inputs(parts, reference, 2, True)
        with self.assertRaises(ValueError):
            check_inputs(parts[::-1], reference, 2, True)
        with self.assertRaises(ValueError):
            check_inputs(parts, reference, 2, False)
        parts[0].read_bytes.return_value = b"".join(records[:4])
        parts[1].read_bytes.return_value = b"".join(records[4:])
        check_inputs(parts, reference, 2, False)

    def test_barrier_waits_for_every_proof(self):
        workers = [
            SimpleNamespace(stdin=io.StringIO(), stdout=Mock(), pid=i) for i in range(2)
        ]
        seen = [0, 0]

        def result(i):
            seen[i] += 1
            trial = seen[i]
            for w in workers:
                self.assertEqual(w.stdin.getvalue(), "1" * trial)
            return f"sha256-p256,2,{trial},1,2,3,4,10,9,{100 + i}\n"

        for i, worker in enumerate(workers):
            worker.stdout.readline.side_effect = lambda i=i: result(i)
        ticks = [0, 1_000_000, 4_000_000, 6_000_000]
        with patch("benchmark_signature_stream.time.monotonic_ns", side_effect=ticks):
            elapsed, summary = measure_groups(workers, 2, 3)
        self.assertEqual(elapsed, 0.006)
        self.assertEqual(summary, ",4,6,603,2.000000,3.000000")
        self.assertEqual(seen, [3, 3])

    def test_incomplete_groups_are_rejected_before_launch(self):
        args = SimpleNamespace(group_size=4, cpus=range(12))
        with self.assertRaises(ValueError):
            measure(args, 3, bytes(160 * 12))
        with self.assertRaises(ValueError):
            measure(args, 2, bytes(160 * 6))


if __name__ == "__main__":
    unittest.main()
