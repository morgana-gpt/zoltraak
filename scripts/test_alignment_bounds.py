import csv
import unittest

from alignment_bounds import BOUNDS, envelope, layouts, limits, max_batches, max_popcounts


class AlignmentBounds(unittest.TestCase):
    def test_all_small_distributions(self):
        # Max-plus convolution tries every possible count for each new path.
        def check(cost, maximum):
            single = list(map(cost, range(291)))
            best = single
            for k in range(1, 33):
                if k > 1:
                    best = [
                        max(best[n - i] + single[i] for i in range(n + 1))
                        for n in range(len(best))
                    ]
                self.assertEqual(best, [maximum(n, k) for n in range(len(best))])

        check(int.bit_count, max_popcounts)
        for size in (1, 8, 128):
            check(lambda n: (n + size - 1) // size,
                  lambda n, k: max_batches(n, k, size))

    def test_generated_widths(self):
        variants = layouts(BOUNDS)
        for name, records in variants.items():
            with self.subTest(layout=name):
                for base, r in zip(variants["base"], records, strict=True):
                    for field in ("boolean", "witness", "groups", "words"):
                        self.assertEqual(base[field] - r[field], r["save_" + field])
                        self.assertGreaterEqual(r["save_" + field], 0)
                    self.assertEqual(r["groups"], (r["boolean"] + 63) // 64)
                    self.assertEqual(r["words"], (r["witness"] + 63) // 64)
                    self.assertEqual(r["dst_tiles"], r["words"].bit_count())
                    self.assertEqual(r["src_tiles"], base["words"].bit_count())
                    self.assertEqual(envelope([r]), (r["extra128"], r["nonincrease_from"]))
        self.assertEqual(envelope(variants["short4"]), (102, 4609))
        self.assertEqual(envelope(variants["all16"]), (9858, 319617))

    def test_reproduce_trace_limits(self):
        variants = layouts(BOUNDS)
        blocks = {}
        with BOUNDS.with_name("rcs-align-calls.csv").open() as f:
            for r in csv.DictReader(f):
                widths = blocks.setdefault((r["block"], r["gas"]), [])
                self.assertEqual(int(r["width"]), len(widths))
                widths.append([int(r[f"lane{i}"]) for i in range(32)])
        self.assertEqual(sum(int(g) for _, g in blocks), 445399117)
        seen = set()
        with BOUNDS.with_name("rcs-align-limits.csv").open() as f:
            for r in csv.DictReader(f):
                name = r["layout"]
                seen.add((name, r["block"]))
                widths = blocks[r["block"], r["gas"]]
                counts = [sum(v) for v in widths]
                rows = variants[name]
                tiles, batches, words = limits(rows, counts)
                _, _, original = limits(variants["base"], counts)
                self.assertEqual(tiles, int(r["max_tiles"]))
                self.assertEqual(batches, int(r["max_128"]))
                self.assertEqual(original - words, int(r["words_saved"]))
                trace_tiles = 0
                for size in (128, 4096):
                    before = actual = worst = 0
                    for w, lanes in zip(rows, widths, strict=True):
                        paths = w["paths"]
                        step = 32 // paths
                        grouped = [sum(lanes[i:i + step]) for i in range(0, 32, step)]
                        if size == 128:
                            trace_tiles += w["dst_tiles"] * sum(n.bit_count() for n in grouped)
                        before += (w["save_groups"] + w["groups"]) * max_batches(sum(lanes), 1, size)
                        actual += w["groups"] * sum((n + size - 1) // size for n in grouped)
                        worst += w["groups"] * max_batches(sum(lanes), paths, size)
                    self.assertEqual(before, int(r[f"base_{size}"]))
                    self.assertEqual(actual, int(r[f"trace_{size}"]))
                    self.assertEqual(worst, int(r[f"max_{size}"]))
                    self.assertLessEqual(actual, worst)
                self.assertEqual(trace_tiles, int(r["trace_tiles"]))
                self.assertLessEqual(trace_tiles, tiles)
        self.assertEqual(len(seen), len(blocks) * len(variants))

    def test_big_and_empty(self):
        self.assertEqual(max_batches(0, 32, 128), 0)
        self.assertEqual(max_popcounts(1 << 31, 2), 32)
        self.assertEqual(max_batches(1 << 31, 2, 128), (1 << 24) + 1)
        for n, k in [(-1, 1), (42, 0)]:
            with self.assertRaises(ValueError):
                max_popcounts(n, k)
            with self.assertRaises(ValueError):
                max_batches(n, k, 128)


if __name__ == "__main__":
    unittest.main()
