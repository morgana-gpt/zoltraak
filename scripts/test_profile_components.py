import unittest

from profile_components import replay, static_sizes


class ProfileTest(unittest.TestCase):
    def setUp(self):
        self.components = [
            dict(name=name, witness_bits=8, io_bits=2, boolean_targets=n,
                 field_targets=0, vspark_ops=3)
            for name, n in [("a", 2), ("b", 4), ("a", 7)]
        ]

    def test_unused_variant_bounds_the_observed_calls(self):
        rows = replay(self.components, [3, 2, 0], "boolean_targets")
        self.assertEqual(rows, [("b", 2, 8, 8), ("a", 3, 6, 21)])
        self.assertEqual(replay(self.components, [0, 0, 0], "io_bits"), [])

    def test_shared_definitions_count_once(self):
        total = dict(witness_bits=24, io_bits=6, boolean_targets=13,
                     field_targets=0, vspark_ops=5)
        stats = dict(total=total, components=self.components)
        self.assertEqual(static_sizes(stats), total)
        self.assertEqual(static_sizes(dict(stats, vspark_bytes=120))["vspark_bytes"], 120)
        with self.assertRaises(ValueError):
            static_sizes(dict(stats, vspark_bytes=-1))
        total["witness_bits"] += 1
        with self.assertRaises(ValueError):
            static_sizes(stats)

    def test_rejects_invalid_counts_and_nonadditive_metric(self):
        for counts in [[1, 2], [0, 1, 0, 2], [-1, 0, 0]]:
            with self.assertRaises(ValueError):
                replay(self.components, counts, "witness_bits")
        with self.assertRaises(ValueError):
            replay(self.components, [1, 1, 1], "vspark_ops")
