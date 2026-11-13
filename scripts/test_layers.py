"""Unit tests for diagnostic measurement; no numerical acceptance thresholds."""
import unittest
import tempfile
from pathlib import Path
from measure_layers import values, stats, measure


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
