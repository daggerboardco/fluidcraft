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

    def test_main_uses_generated_identity(self):
        import ast
        import types
        import check_layers14
        for source in ['washer.step', 'pump housing.step', 'inlet.step']:
            with self.subTest(source=source), tempfile.TemporaryDirectory() as d:
                root = Path(d)
                folder = root/'enabled/constant/geometry'
                folder.mkdir(parents=True)
                name = 'washer' if source == 'washer.step' else 'importedSurface'
                (folder/(name+'.stl')).write_text('solid surface')
                measurement = {n: {'covered_face_fraction': 1} for n in
                               ['lowerWall', 'upperWall', 'sideWalls', name]}
                # Execute the actual main consumer loop, not a second implementation.
                tree = ast.parse(Path(check_layers14.__file__).read_text())
                main = next(n for n in tree.body if isinstance(n, ast.FunctionDef) and n.name == 'main')
                loop = next(n for n in main.body if isinstance(n, ast.For)
                            and 'lowerWall' in ast.unparse(n.iter))
                code = compile(ast.Module(body=[loop], type_ignores=[]), '<consumer>', 'exec')
                env = dict(measurement=measurement, root=root,
                           args=types.SimpleNamespace(geometry=Path(source)),
                           imported_surface_name=imported_surface_name)
                exec(code, env)
                old = ast.parse("for patch in ['lowerWall', 'upperWall', 'sideWalls', args.geometry.stem]: assert measurement[patch]['covered_face_fraction'] > 0")
                if name != Path(source).stem:
                    with self.assertRaises(KeyError):
                        exec(compile(old, '<old-consumer>', 'exec'), env)
