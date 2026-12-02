"""Unit tests for the paired timing harness (#17), with stand-in commands."""
import tempfile
import unittest
from pathlib import Path
from paired_timing import largest_difference, numbers, pairs, summary


class PairedTiming(unittest.TestCase):
    def case(self, root):
        case = Path(root) / 'case'
        case.mkdir()
        (case / 'input').write_text('1.0 2.0 3.0\n')
        return case

    def test_equivalent_runs_give_a_speedup_and_alternate_order(self):
        with tempfile.TemporaryDirectory() as root:
            case = self.case(root)
            slow = 'sleep 0.2; cp input result'
            fast = 'sleep 0.05; cp input result'
            results = pairs(case, slow, fast, 2, 'result', 1e-9)
            self.assertEqual(results[0]['order'], ['baseline', 'candidate'])
            self.assertEqual(results[1]['order'], ['candidate', 'baseline'])
            s = summary(results)
            self.assertEqual(s['equivalent_pairs'], 2)
            self.assertGreater(s['speedup'], 1.5)
            # The prepared case itself is never written to.
            self.assertFalse((case / 'result').exists())

    def test_different_results_claim_no_speedup(self):
        with tempfile.TemporaryDirectory() as root:
            case = self.case(root)
            results = pairs(case, 'cp input result', 'echo "1.0 2.0 3.1" > result', 1, 'result', 1e-6)
            self.assertFalse(results[0]['equivalent'])
            self.assertAlmostEqual(results[0]['largest_relative_difference'], 0.1 / 3.1)
            self.assertIsNone(summary(results)['speedup'])

    def test_a_failed_run_is_not_equivalent(self):
        with tempfile.TemporaryDirectory() as root:
            case = self.case(root)
            results = pairs(case, 'cp input result', 'exit 3', 1, 'result', 1e-6)
            self.assertEqual(results[0]['candidate']['exit'], 3)
            self.assertIsNone(summary(results)['speedup'])

    def test_field_numbers_and_shapes(self):
        with tempfile.TemporaryDirectory() as root:
            f = Path(root) / 'p'
            f.write_text('internalField nonuniform List<scalar> 3 (1e-3 -2.5 .5);\n')
            # The list length comes first, then the values.
            self.assertEqual(numbers(f), [3.0, 1e-3, -2.5, 0.5])
        self.assertEqual(largest_difference([1, 2], [1, 2]), 0)
        self.assertEqual(largest_difference([1], [1, 2]), float('inf'))


if __name__ == '__main__':
    unittest.main()
