import unittest

from profile_components import (aggregate_counts, replay, static_sizes,
                                tuple_histogram, tuple_summary)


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

    def test_aggregate_keeps_each_physical_path(self):
        counts = aggregate_counts(self.components, iter([[2, 1, 0], [1, 0, 1]]))
        self.assertEqual(counts, [3, 1, 1])
        self.assertEqual(replay(self.components, counts, "boolean_targets"),
                         [("a", 4, 13, 28), ("b", 1, 4, 4)])
        self.components[2]["boolean_targets"] = 65
        self.assertEqual(replay(self.components, counts, "boolean_packs"),
                         [("a", 4, 5, 8), ("b", 1, 1, 1)])
        layout = [dict(slots=s) for s in [(0, 1), (4, 5), (2, 1)]]
        self.assertEqual(replay(self.components, counts, "tuple_slots", layout),
                         [("b", 1, 9, 9), ("a", 4, 6, 12)])

    def test_aggregate_rejects_bad_input_before_summing(self):
        for bad in [[0, -1, 0], [True, 0, 0], [0, 1], [0] * 4]:
            with self.assertRaises(ValueError):
                aggregate_counts(self.components, [[1, 1, 1], bad])
        for layout in [None, [], [{"slots": [0, 0]}] * 4]:
            with self.assertRaises(ValueError):
                replay(self.components, [0, 1, 0], "tuple_slots", layout)

    def test_tuple_widths_weight_messages_and_keep_directions_separate(self):
        stats = dict(components=self.components,
                     layout=[dict(slots=p) for p in [[2, 1], [0, 1], [1, 1]]],
                     tuple_bits=[[[1, 65], [66]], [[], [1152]], [[99], [99]]])
        counts = aggregate_counts(self.components, [[2, 0, 0], [1, 1, 0]])
        widths = tuple_histogram(stats, counts, "send")
        self.assertEqual(widths, {1: 3, 65: 3})
        self.assertEqual(tuple_summary(widths),
                         dict(tuples=6, bits=198, mean_bits=33, mean_words=1.5,
                              p50_bits=1, p90_bits=65, p99_bits=65))
        self.assertEqual(tuple_histogram(stats, counts, "receive"), {66: 3, 1152: 1})
        self.assertEqual(tuple_summary(tuple_histogram(stats, [0, 0, 0], "send")),
                         {"tuples": 0})

    def test_tuple_widths_reject_mismatched_layout_and_invalid_lengths(self):
        stats = dict(components=self.components, layout=[dict(slots=[1, 0])] * 3)
        for widths in (None, [], [None] * 3, [[[], []]] * 3, [[[True], []]] * 3,
                       [[[1], None]] * 3, [[[-1], []]] * 3):
            with self.assertRaises(ValueError):
                tuple_histogram(dict(stats, tuple_bits=widths), [1, 0, 0], "send")

    def test_channel_sources_and_references_are_distinct_measures(self):
        channels = [dict(channel_bits=n, references=m) for n, m in [(4, 9), (6, 6), (7, 10)]]
        counts = [2, 1, 0]
        self.assertEqual(replay(self.components, counts, "channel_bits", channels=channels),
                         [("a", 2, 8, 14), ("b", 1, 6, 6)])
        self.assertEqual(replay(self.components, counts, "references", channels=channels),
                         [("a", 2, 18, 20), ("b", 1, 6, 6)])
        for bad in [None, channels[:2], channels + [{}], [{}] * 3,
                    [dict(channel_bits=n) for n in [True, 0, -1]]]:
            with self.assertRaises(ValueError):
                replay(self.components, counts, "channel_bits", channels=bad)

    def test_rejects_invalid_counts_and_nonadditive_metric(self):
        for counts in [[1, 2], [0, 1, 0, 2], [-1, 0, 0]]:
            with self.assertRaises(ValueError):
                replay(self.components, counts, "witness_bits")
        with self.assertRaises(ValueError):
            replay(self.components, [1, 1, 1], "vspark_ops")
