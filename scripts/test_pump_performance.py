"""Unit tests for the pump performance arithmetic (#13); no solver."""
import math
import unittest
from pump_performance import G, performance


class PumpPerformance(unittest.TestCase):
    def test_a_hand_worked_point(self):
        # Water, 20 m of head at 10 l/s, 1450 rpm, 15 N m on the shaft.
        rise = 1000 * G * 20
        r = performance(100_000, 100_000 + rise, 0.010, 1000, 15, 1450)
        self.assertAlmostEqual(r['head_m'], 20)
        self.assertAlmostEqual(r['hydraulic_power_w'], 0.010 * rise)
        self.assertAlmostEqual(r['shaft_power_w'], 15 * 2 * math.pi * 1450 / 60)
        self.assertAlmostEqual(r['efficiency'], 0.010 * rise / (15 * 2 * math.pi * 1450 / 60))

    def test_kinematic_pressures_are_converted(self):
        a = performance(0, 196.133, 0.01, 1000, 15, 1450, kinematic=True)
        b = performance(0, 196_133, 0.01, 1000, 15, 1450)
        self.assertAlmostEqual(a['head_m'], b['head_m'])

    def test_impossible_inputs_are_refused(self):
        for args in [(0, 1, 0.01, 0, 1, 1), (0, 1, 0, 1000, 1, 1), (0, 1, 0.01, 1000, -1, 1450)]:
            with self.assertRaises(ValueError):
                performance(*args)


if __name__ == '__main__':
    unittest.main()
