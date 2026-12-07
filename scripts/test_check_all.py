#!/usr/bin/env python3
"""Tests for scripts/check_all.py, the one-command CI battery."""

import unittest

import check_all


class StepsTest(unittest.TestCase):
    def test_step_names_are_unique(self):
        names = [name for name, *_ in check_all.STEPS]
        self.assertEqual(len(names), len(set(names)))

    def test_quick_skips_only_the_release_build_and_its_suites(self):
        self.assertEqual(
            check_all.QUICK_SKIP,
            {
                "build (release)",
                "test read-only inspection",
                "test material CLI integration",
            },
        )
        self.assertTrue(check_all.QUICK_SKIP <= {name for name, *_ in check_all.STEPS})

    def test_every_python_step_points_at_a_file_that_exists(self):
        import os

        root = os.path.dirname(os.path.dirname(os.path.abspath(check_all.__file__)))
        for name, command, _env, _build in check_all.STEPS:
            if command is None:
                continue
            for arg in command:
                if arg.startswith("scripts/") and arg.endswith(".py"):
                    self.assertTrue(
                        os.path.isfile(os.path.join(root, arg)),
                        f"{name} refers to {arg}, which does not exist",
                    )


if __name__ == "__main__":
    unittest.main()
