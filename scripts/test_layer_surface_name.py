import tempfile
import unittest
from pathlib import Path
from check_layers14 import imported_surface_name

class SurfaceIdentity(unittest.TestCase):
    def test_generated_identity_not_original_filename(self):
        for name in ['washer', 'importedSurface']:
            with self.subTest(name=name), tempfile.TemporaryDirectory() as d:
                case = Path(d)
                folder = case/'constant/geometry'
                folder.mkdir(parents=True)
                (folder/(name+'.stl')).write_text('solid surface')
                self.assertEqual(imported_surface_name(case), name)
                measurement = {name: {'covered_face_fraction': 1}}
                self.assertGreater(measurement[imported_surface_name(case)]['covered_face_fraction'], 0)

    def test_missing_or_ambiguous_identity_fails(self):
        with tempfile.TemporaryDirectory() as d:
            case = Path(d)
            with self.assertRaises(RuntimeError):
                imported_surface_name(case)
            folder = case/'constant/geometry'
            folder.mkdir(parents=True)
            for name in ['first', 'second']:
                (folder/(name+'.stl')).write_text('solid surface')
            with self.assertRaises(RuntimeError):
                imported_surface_name(case)

    def test_coverage_is_checked_on_the_generated_identity(self):
        from check_layers14 import check_coverage
        from test_case_patches import box_patches, write_case
        inflow, pressure, *sides = box_patches()
        for source in ['washer.step', 'pump housing.step', 'inlet.step']:
            with self.subTest(source=source), tempfile.TemporaryDirectory() as d:
                case = Path(d)/'enabled'
                name = 'washer' if source == 'washer.step' else 'importedSurface'
                write_case(case, inflow, pressure, sides, surface=name)
                measurement = {n: {'covered_face_fraction': 1} for n in sides + [name]}
                check_coverage(case, measurement)
                if name != Path(source).stem:
                    with self.assertRaises(KeyError):
                        measurement[Path(source).stem]
