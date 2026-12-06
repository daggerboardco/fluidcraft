"""Unit tests for diagnostic measurement; no numerical acceptance thresholds."""
import unittest
import tempfile
from pathlib import Path
from measure_layers import values, stats, measure
from layer_criteria import APPROVED, check


class LayerMeasurement(unittest.TestCase):
    def test_uniform_and_nonuniform(self):
        self.assertEqual(values('wall { value uniform 5; }', 'wall', 2), [5, 5])
        self.assertEqual(values('wall { value nonuniform List<scalar> 3 (0 2 5); }', 'wall', 3), [0, 2, 5])

    def test_invalid(self):
        for text in ['wall { value uniform nan; }', 'wall { value uniform -1; }',
                     'wall { value nonuniform List<scalar> 3 (0 1); }', 'other { value uniform 5; }']:
            with self.assertRaises(ValueError):
                values(text, 'wall', 3)

    def test_statistics_include_zero(self):
        self.assertEqual(stats([0, 1, 2])['mean'], 1)
        self.assertEqual(stats([0, 1, 2])['min'], 0)
        self.assertIsNone(stats([]))

    def test_area_weighting_and_boundary_only_values(self):
        with tempfile.TemporaryDirectory() as root:
            case = Path(root)
            mesh = case/'constant/polyMesh'
            mesh.mkdir(parents=True)
            (case/'0').mkdir()
            (mesh/'boundary').write_text('wall { nFaces 2; startFace 0; }')
            (mesh/'points').write_text('6 ((0 0 0) (1 0 0) (1 1 0) (0 1 0) (3 0 0) (3 1 0))')
            (mesh/'faces').write_text('2 (4(0 1 2 3) 4(1 4 5 2))')
            for field, data in [('nSurfaceLayers', '0 5'), ('thickness', '0 0.1'), ('thicknessFraction', '0 0.5')]:
                (case/'0'/field).write_text('internalField uniform 999; boundaryField { wall { value nonuniform List<scalar> 2 ('+data+'); } }')
            result = measure(case)['wall']
            self.assertEqual(result['covered_face_fraction'], 0.5)
            self.assertAlmostEqual(result['covered_area_fraction'], 2/3)
            self.assertEqual(result['thickness_m_all']['mean'], 0.05)
            self.assertEqual(result['thickness_m_covered']['mean'], 0.1)

    def test_requested_layers_follow_the_option(self):
        with tempfile.TemporaryDirectory() as root:
            case = Path(root)
            mesh = case/'constant/polyMesh'
            mesh.mkdir(parents=True)
            (case/'0').mkdir()
            (mesh/'boundary').write_text('wall { nFaces 1; startFace 0; }')
            (mesh/'points').write_text('4 ((0 0 0) (1 0 0) (1 1 0) (0 1 0))')
            (mesh/'faces').write_text('1 (4(0 1 2 3))')
            for field, data in [('nSurfaceLayers', '3'), ('thickness', '0.1'), ('thicknessFraction', '0.9')]:
                (case/'0'/field).write_text('boundaryField { wall { value nonuniform List<scalar> 1 ('+data+'); } }')
            self.assertEqual(measure(case, 3)['wall']['full_count_area_fraction'], 1.0)
            self.assertEqual(measure(case, 5)['wall']['full_count_area_fraction'], 0.0)
            with self.assertRaises(ValueError):
                measure(case, 2)  # more layers than requested


class ApprovedCriteria(unittest.TestCase):
    def measured(self, covered, full, median):
        return {'covered_area_fraction': covered, 'full_count_area_fraction': full,
                'thickness_fraction_covered': {'median': median}}

    def test_walls_are_checked_and_openings_are_not(self):
        result = check({'wall': self.measured(0.99, 0.9, 0.8), 'inlet': self.measured(0, 0, 0)}, {'wall'})
        self.assertEqual(result['wall'], ('pass', []))
        self.assertEqual(result['inlet'], ('not checked', None))

    def test_each_shortfall_is_named(self):
        verdict, reasons = check({'wall': self.measured(0.8, 0.2, 0.5)}, {'wall'})['wall']
        self.assertEqual(verdict, 'fail')
        self.assertEqual(len(reasons), 3)
        self.assertTrue(reasons[0].startswith('covered area 80.0% < 95%'))

    def test_thresholds_are_parameters_and_the_approved_values_are_recorded(self):
        self.assertEqual(APPROVED, {'covered_area': 0.95, 'full_area': 0.80, 'thickness_median': 0.75})
        loose = {'covered_area': 0.5, 'full_area': 0.1, 'thickness_median': 0.4}
        self.assertEqual(check({'w': self.measured(0.8, 0.2, 0.5)}, {'w'}, loose)['w'][0], 'pass')
        # A patch with no covered faces has no thickness median: it fails.
        empty = {'covered_area_fraction': 1, 'full_count_area_fraction': 1, 'thickness_fraction_covered': None}
        self.assertEqual(check({'w': empty}, {'w'})['w'][0], 'fail')

    def test_a_named_wall_missing_from_the_measurement_fails(self):
        result = check({'wall': self.measured(0.99, 0.9, 0.8)}, {'wall', 'walls'})
        self.assertEqual(result['walls'], ('fail', ['not in the measurement']))
        self.assertEqual(result['wall'], ('pass', []))

    def test_missing_or_non_finite_values_fail(self):
        nan = float('nan')
        verdict, reasons = check({'w': self.measured(nan, nan, nan)}, {'w'})['w']
        self.assertEqual((verdict, len(reasons)), ('fail', 3))
        verdict, reasons = check({'w': {'thickness_fraction_covered': {}}}, {'w'})['w']
        self.assertEqual((verdict, len(reasons)), ('fail', 3))

    def test_a_value_exactly_at_the_minimum_passes(self):
        self.assertEqual(check({'w': self.measured(0.95, 0.80, 0.75)}, {'w'})['w'], ('pass', []))

    def test_booleans_are_not_values_and_missing_ones_are_named(self):
        verdict, reasons = check({'w': self.measured(True, True, True)}, {'w'})['w']
        self.assertEqual((verdict, len(reasons)), ('fail', 3))
        reasons = check({'w': self.measured(0.99, 0.9, None) | {'thickness_fraction_covered': None}}, {'w'})['w'][1]
        self.assertEqual(reasons, ['thickness median missing < 0.75'])
